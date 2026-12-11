//! Import of bookmarks, history and passwords from other browsers (same Windows
//! user), plus password CSV and Netscape bookmark HTML files.
//!
//! Security notes: the UI can only select sources that detection returned, or
//! the one file the user last picked in the native dialog. Copies of foreign
//! SQLite files live in a temp dir that is always removed.

use crate::private_rules::CookieData;
use crate::vault::{Bookmark, HistoryEntry, Login};
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::AppHandle;
use zeroize::Zeroizing;

const MAX_FILE: u64 = 20 * 1024 * 1024;
const HISTORY_LIMIT: usize = 5000;

// ==== pure helpers begin ====

/// Chromium time (µs since 1601-01-01) to unix seconds.
fn chromium_us_to_unix(us: i64) -> Option<u64> {
    if us <= 0 {
        return None;
    }
    let s = us / 1_000_000 - 11_644_473_600;
    if s > 0 {
        Some(s as u64)
    } else {
        None
    }
}

/// Firefox time (µs since unix epoch) to unix seconds.
fn unix_us_to_secs(us: i64) -> Option<u64> {
    if us > 0 {
        Some((us / 1_000_000) as u64)
    } else {
        None
    }
}

/// Some exporters write ms or µs instead of seconds.
fn normalize_secs(v: u64) -> u64 {
    if v > 100_000_000_000_000 {
        v / 1_000_000
    } else if v > 100_000_000_000 {
        v / 1_000
    } else {
        v
    }
}

/// Returns the trimmed URL if it is a valid http(s) URL.
fn http_url(s: &str) -> Option<String> {
    let s = s.trim();
    let u = tauri::Url::parse(s).ok()?;
    if u.scheme() == "http" || u.scheme() == "https" {
        Some(s.to_string())
    } else {
        None
    }
}

/// scheme://host[:port] of an http(s) URL.
fn origin_of(s: &str) -> Option<String> {
    let u = tauri::Url::parse(s.trim()).ok()?;
    if u.scheme() != "http" && u.scheme() != "https" {
        return None;
    }
    let o = u.origin().ascii_serialization();
    if o == "null" {
        None
    } else {
        Some(o)
    }
}

/// Walks the roots of a Chromium "Bookmarks" file.
fn chromium_bookmarks_from_json(v: &Value, now: u64) -> Vec<Bookmark> {
    fn walk(n: &Value, out: &mut Vec<Bookmark>, now: u64, depth: usize) {
        if depth > 64 {
            return;
        }
        match n.get("type").and_then(Value::as_str) {
            Some("url") => {
                let Some(url) = n.get("url").and_then(Value::as_str).and_then(http_url) else {
                    return;
                };
                let title = n.get("name").and_then(Value::as_str).unwrap_or("").trim();
                let added = n
                    .get("date_added")
                    .and_then(|d| d.as_str().map(str::to_string).or_else(|| d.as_i64().map(|x| x.to_string())))
                    .and_then(|d| d.parse::<i64>().ok())
                    .and_then(chromium_us_to_unix)
                    .unwrap_or(now);
                out.push(Bookmark {
                    title: if title.is_empty() { url.clone() } else { title.to_string() },
                    url,
                    added,
                });
            }
            _ => {
                if let Some(ch) = n.get("children").and_then(Value::as_array) {
                    for c in ch {
                        walk(c, out, now, depth + 1);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    if let Some(roots) = v.get("roots") {
        for k in ["bookmark_bar", "other", "synced"] {
            if let Some(r) = roots.get(k) {
                walk(r, &mut out, now, 0);
            }
        }
    }
    out
}

/// Decodes the basic named entities and numeric references in one pass.
fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some(end) = rest.find(';').filter(|&e| e <= 10) {
            let ent = &rest[1..end];
            let rep = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with('#') => {
                    let n = &ent[1..];
                    let cp = if let Some(h) = n.strip_prefix('x').or_else(|| n.strip_prefix('X')) {
                        u32::from_str_radix(h, 16).ok()
                    } else {
                        n.parse::<u32>().ok()
                    };
                    cp.and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(c) = rep {
                out.push(c);
                rest = &rest[end + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

/// Finds the closing '>' of a tag, ignoring '>' inside quoted attribute values.
fn find_tag_end(b: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    let mut quote: Option<u8> = None;
    while i < b.len() {
        let c = b[i];
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None => {
                if c == b'>' {
                    return Some(i);
                }
                if c == b'"' || c == b'\'' {
                    // only a quote right after '=' opens a value
                    let mut j = i;
                    while j > from && b[j - 1].is_ascii_whitespace() {
                        j -= 1;
                    }
                    if j > from && b[j - 1] == b'=' {
                        quote = Some(c);
                    }
                }
            }
        }
        i += 1;
    }
    None
}

/// Parses `name="value"` pairs of a tag body; names are lowercased.
fn parse_attrs(t: &str) -> Vec<(String, String)> {
    let b = t.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let s = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        if s == i {
            i += 1;
            continue;
        }
        let name = t[s..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut val = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                val = t[vs..i].to_string();
                if i < b.len() {
                    i += 1;
                }
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                val = t[vs..i].to_string();
            }
        }
        out.push((name, val));
    }
    out
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// Scans Netscape bookmark HTML for `<A HREF=.. ADD_DATE=..>title</A>`.
fn parse_netscape(html: &str, now: u64) -> Vec<Bookmark> {
    let lower = html.to_ascii_lowercase();
    let lb = lower.as_bytes();
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(rel) = lower[pos..].find("<a") {
        let after = pos + rel + 2;
        if after >= lb.len() || !lb[after].is_ascii_whitespace() {
            pos = after;
            continue;
        }
        let Some(gt) = find_tag_end(html.as_bytes(), after) else {
            break;
        };
        let attrs = parse_attrs(&html[after..gt]);
        let tstart = gt + 1;
        let tend = lower[tstart..].find("</a").map(|r| tstart + r).unwrap_or(lb.len());
        let get = |n: &str| attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
        if let Some(url) = get("href").map(decode_entities).and_then(|u| http_url(&u)) {
            let title = decode_entities(&strip_tags(&html[tstart..tend])).trim().to_string();
            let added = get("add_date")
                .and_then(|d| d.trim().parse::<u64>().ok())
                .map(normalize_secs)
                .filter(|&d| d > 0)
                .unwrap_or(now);
            out.push(Bookmark {
                title: if title.is_empty() { url.clone() } else { title },
                url,
                added,
            });
        }
        pos = tend;
        if pos >= lb.len() {
            break;
        }
    }
    out
}

/// Column indices (url, username, password) detected by header name.
fn detect_columns(headers: &[String]) -> (Option<usize>, Option<usize>, Option<usize>) {
    let h: Vec<String> = headers.iter().map(|s| s.trim().to_lowercase()).collect();
    let find = |names: &[&str]| names.iter().find_map(|n| h.iter().position(|x| x == n));
    (
        find(&["url", "login_uri", "website", "origin"]),
        find(&["username", "login_username", "user", "login"]),
        find(&["password", "login_password"]),
    )
}

/// Parses a password CSV. Returns (logins, skipped rows).
fn parse_csv_logins(data: &[u8], source: &str, now: u64) -> Result<(Vec<Login>, usize), String> {
    let data = data.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(data);
    let mut rdr = csv::ReaderBuilder::new().flexible(true).has_headers(true).from_reader(data);
    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| format!("CSV nicht lesbar ({e})"))?
        .iter()
        .map(str::to_string)
        .collect();
    let (cu, cn, cp) = detect_columns(&headers);
    let (Some(cu), Some(cp)) = (cu, cp) else {
        return Err("Spalten für URL und Passwort nicht erkannt".to_string());
    };
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for rec in rdr.records() {
        let Ok(rec) = rec else {
            skipped += 1;
            continue;
        };
        let pw = rec.get(cp).unwrap_or("");
        // Bitwarden may hold several newline-separated URIs; take the first http(s) one
        let url = rec
            .get(cu)
            .unwrap_or("")
            .split_whitespace()
            .find_map(|u| origin_of(u).map(|o| (o, u)));
        match (url, pw.is_empty()) {
            (Some((origin, _)), false) => out.push(Login {
                origin,
                username: cn.and_then(|i| rec.get(i)).unwrap_or("").to_string(),
                password: pw.to_string(),
                added: now,
                source: source.to_string(),
            }),
            _ => skipped += 1,
        }
    }
    Ok((out, skipped))
}

/// AES-256-GCM decrypt of a Chromium "v10"/"v11" blob.
#[cfg_attr(not(windows), allow(dead_code))]
fn chromium_gcm_decrypt(key: &[u8], blob: &[u8]) -> Option<String> {
    let mut pt = chromium_gcm_decrypt_bytes(key, blob)?;
    String::from_utf8(std::mem::take(&mut *pt)).ok()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn chromium_gcm_decrypt_bytes(key: &[u8], blob: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Nonce};
    if key.len() != 32 || blob.len() < 3 + 12 + 16 {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    cipher.decrypt(Nonce::from_slice(&blob[3..15]), &blob[15..]).ok().map(Zeroizing::new)
}

/// Decrypted Chromium cookie value: since cookie DB version 24 the plaintext
/// starts with SHA-256(host) (32 bytes), which is not part of the value.
#[cfg_attr(not(windows), allow(dead_code))]
fn chromium_cookie_plain(plain: &[u8], db_version: i64) -> Option<String> {
    let v = if db_version >= 24 { plain.get(32..)? } else { plain };
    String::from_utf8(v.to_vec()).ok()
}

/// Chromium cookie expiry (µs since 1601, 0 = session) -> (unix secs, session).
#[cfg_attr(not(windows), allow(dead_code))]
fn chromium_cookie_expiry(us: i64) -> (f64, bool) {
    match chromium_us_to_unix(us) {
        Some(s) => (s as f64, false),
        None => (-1.0, true),
    }
}

/// Firefox cookie expiry: seconds in older, milliseconds in newer versions.
fn firefox_cookie_expiry(v: i64) -> f64 {
    if v > 100_000_000_000 {
        (v / 1000) as f64
    } else {
        v as f64
    }
}

/// Chromium samesite column (-1 unspecified, 0 none, 1 lax, 2 strict) -> WebView2 kind.
fn same_site_kind(v: i64) -> i32 {
    match v {
        0 => 0,
        2 => 2,
        _ => 1,
    }
}

/// Extracts the DPAPI-protected key from Local State JSON (prefix stripped).
#[cfg_attr(not(windows), allow(dead_code))]
fn encrypted_key_from_local_state(json: &str) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let b64 = v
        .pointer("/os_crypt/encrypted_key")
        .and_then(Value::as_str)
        .ok_or_else(|| "kein Schlüssel in Local State".to_string())?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| e.to_string())?;
    raw.strip_prefix(b"DPAPI".as_slice())
        .map(<[u8]>::to_vec)
        .ok_or_else(|| "unbekanntes Schlüsselformat".to_string())
}

// ==== pure helpers end ====

// ---------------------------------------------------------------- detection

#[derive(Serialize)]
pub struct Source {
    pub browser: String,
    pub name: String,
    pub profile: String,
    pub profile_name: String,
    pub path: String,
    pub bookmarks: bool,
    pub history: bool,
    pub passwords: bool,
    pub passwords_direct: bool,
    pub cookies: bool,
}

#[derive(Serialize, Default)]
pub struct ImportResult {
    pub bookmarks: usize,
    pub history: usize,
    pub passwords: usize,
    pub passwords_skipped: usize,
    pub cookies: usize,
    pub cookies_skipped: usize,
    pub errors: Vec<String>,
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| !p.as_os_str().is_empty())
}

fn join_rel(base: &Path, rel: &str) -> PathBuf {
    rel.split('\\').fold(base.to_path_buf(), |p, c| p.join(c))
}

/// Firefox and its forks (same profile format).
fn is_gecko(browser: &str) -> bool {
    matches!(browser, "firefox" | "waterfox" | "librewolf" | "floorp" | "zen")
}

#[cfg_attr(not(windows), allow(dead_code))]
/// Local State (holds the DPAPI-wrapped key) for a Chromium profile: in the
/// profile dir itself (Opera) or one of its parents (User Data, Opera side profiles).
fn local_state_path(_browser: &str, profile: &Path) -> PathBuf {
    profile
        .ancestors()
        .take(3)
        .map(|d| d.join("Local State"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| profile.parent().unwrap_or(profile).join("Local State"))
}

fn chromium_cookie_db(profile: &Path) -> Option<PathBuf> {
    [profile.join("Network").join("Cookies"), profile.join("Cookies")].into_iter().find(|p| p.is_file())
}

fn chromium_source(browser: &str, name: &str, dir: &Path, profile: &str, profile_name: &str) -> Option<Source> {
    let has_b = dir.join("Bookmarks").is_file();
    let has_h = dir.join("History").is_file();
    if !has_b && !has_h {
        return None;
    }
    Some(Source {
        browser: browser.to_string(),
        name: name.to_string(),
        profile: profile.to_string(),
        profile_name: profile_name.to_string(),
        path: dir.to_string_lossy().to_string(),
        bookmarks: has_b,
        history: has_h,
        passwords: dir.join("Login Data").is_file(),
        passwords_direct: true,
        cookies: chromium_cookie_db(dir).is_some(),
    })
}

fn profile_order(n: &str) -> (u8, u32) {
    if n == "Default" {
        (0, 0)
    } else {
        (1, n.trim_start_matches("Profile ").parse().unwrap_or(u32::MAX))
    }
}

fn detect_sources() -> Vec<Source> {
    let mut out = Vec::new();
    if let Some(local) = env_dir("LOCALAPPDATA") {
        for (id, name, rel) in [
            ("chrome", "Google Chrome", "Google\\Chrome\\User Data"),
            ("edge", "Microsoft Edge", "Microsoft\\Edge\\User Data"),
            ("brave", "Brave", "BraveSoftware\\Brave-Browser\\User Data"),
            ("vivaldi", "Vivaldi", "Vivaldi\\User Data"),
            ("chromium", "Chromium", "Chromium\\User Data"),
            ("yandex", "Yandex Browser", "Yandex\\YandexBrowser\\User Data"),
        ] {
            let ud = join_rel(&local, rel);
            let Ok(rd) = fs::read_dir(&ud) else { continue };
            let state: Option<Value> = fs::read_to_string(ud.join("Local State"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok());
            let mut dirs: Vec<String> = rd
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| {
                    n == "Default"
                        || n.strip_prefix("Profile ").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
                })
                .collect();
            dirs.sort_by_key(|n| profile_order(n));
            for d in dirs {
                let pname = state
                    .as_ref()
                    .and_then(|s| s.pointer(&format!("/profile/info_cache/{}/name", d.replace('~', "~0").replace('/', "~1"))))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&d)
                    .to_string();
                if let Some(s) = chromium_source(id, name, &ud.join(&d), &d, &pname) {
                    out.push(s);
                }
            }
        }
    }
    if let Some(roaming) = env_dir("APPDATA") {
        for (id, name, dir) in [
            ("opera", "Opera", "Opera Stable"),
            ("operagx", "Opera GX", "Opera GX Stable"),
        ] {
            let p = roaming.join("Opera Software").join(dir);
            if p.is_dir() {
                if let Some(s) = chromium_source(id, name, &p, dir, name) {
                    out.push(s);
                }
                // extra profiles ("side profiles") of Opera / Opera GX
                if let Ok(rd) = fs::read_dir(p.join("_side_profiles")) {
                    let mut side: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect();
                    side.sort();
                    for (i, sp) in side.iter().enumerate() {
                        let pid = sp.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        if let Some(s) = chromium_source(id, name, sp, &pid, &format!("{name} – Profil {}", i + 2)) {
                            out.push(s);
                        }
                    }
                }
            }
        }
        for (id, name, rel) in [
            ("firefox", "Mozilla Firefox", "Mozilla\\Firefox\\Profiles"),
            ("waterfox", "Waterfox", "Waterfox\\Profiles"),
            ("librewolf", "LibreWolf", "librewolf\\Profiles"),
            ("floorp", "Floorp", "Floorp\\Profiles"),
            ("zen", "Zen Browser", "zen\\Profiles"),
        ] {
        let Ok(rd) = fs::read_dir(join_rel(&roaming, rel)) else { continue };
        {
            let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.join("places.sqlite").is_file()).collect();
            dirs.sort();
            for p in dirs {
                let dn = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let pname = dn.split_once('.').map(|(_, r)| r).filter(|r| !r.is_empty()).unwrap_or(&dn).to_string();
                out.push(Source {
                    browser: id.into(),
                    name: name.into(),
                    profile: dn,
                    profile_name: pname,
                    path: p.to_string_lossy().to_string(),
                    bookmarks: true,
                    history: true,
                    passwords: p.join("logins.json").is_file(),
                    passwords_direct: false,
                    cookies: p.join("cookies.sqlite").is_file(),
                });
            }
        }
        }
    }
    out
}

// ------------------------------------------------------------- sqlite staging

/// Temp dir holding a copy of a foreign database; removed on drop.
struct Staged {
    dir: PathBuf,
    db: PathBuf,
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn stage_db(src: &Path) -> Result<Staged, String> {
    let dir = std::env::temp_dir().join(format!("popbro-import-{:016x}", rand::random::<u64>()));
    fs::create_dir(&dir).map_err(|e| format!("Temp-Ordner: {e}"))?;
    let st = Staged { db: dir.join("db.sqlite"), dir };
    fs::copy(src, &st.db).map_err(|e| format!("Datei nicht lesbar ({e})"))?;
    for suf in ["-wal", "-journal"] {
        let mut s = src.as_os_str().to_owned();
        s.push(suf);
        let s = PathBuf::from(s);
        if s.is_file() {
            let mut d = st.db.as_os_str().to_owned();
            d.push(suf);
            let _ = fs::copy(&s, PathBuf::from(d));
        }
    }
    Ok(st)
}

/// Runs `f` on a private copy of the database (opened read-write only so a
/// copied WAL can be replayed; the original is never touched).
fn with_db<T>(src: &Path, f: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>) -> Result<T, String> {
    use rusqlite::{Connection, OpenFlags};
    let st = stage_db(src)?;
    let conn = Connection::open_with_flags(&st.db, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|e| e.to_string())?;
    let r = f(&conn).map_err(|e| e.to_string());
    drop(conn);
    r
}

// ------------------------------------------------------------------ readers

fn read_json_file(p: &Path) -> Result<Value, String> {
    let len = fs::metadata(p).map_err(|e| e.to_string())?.len();
    if len > 100 * 1024 * 1024 {
        return Err("Datei zu groß".into());
    }
    let s = fs::read_to_string(p).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}

fn chromium_bookmarks(profile: &Path, now: u64) -> Result<Vec<Bookmark>, String> {
    let v = read_json_file(&profile.join("Bookmarks"))?;
    Ok(chromium_bookmarks_from_json(&v, now))
}

fn chromium_history(profile: &Path, now: u64) -> Result<Vec<HistoryEntry>, String> {
    with_db(&profile.join("History"), |c| {
        let mut st = c.prepare(&format!(
            "SELECT url, title, last_visit_time, visit_count FROM urls WHERE hidden = 0 ORDER BY last_visit_time DESC LIMIT {HISTORY_LIMIT}"
        ))?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
        })?;
        let v: Vec<_> = rows
            .filter_map(|r| r.ok())
            .filter_map(|(url, title, t, n)| {
                let url = http_url(&url)?;
                Some(HistoryEntry {
                    url,
                    title: title.unwrap_or_default(),
                    last: chromium_us_to_unix(t).unwrap_or(now),
                    visits: n.clamp(1, u32::MAX as i64) as u32,
                })
            })
            .collect();
        Ok(v)
    })
}

fn firefox_bookmarks(profile: &Path, now: u64) -> Result<Vec<Bookmark>, String> {
    with_db(&profile.join("places.sqlite"), |c| {
        let mut st = c.prepare(
            "SELECT b.title, p.url, b.dateAdded FROM moz_bookmarks b JOIN moz_places p ON b.fk = p.id WHERE b.type = 1",
        )?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<i64>>(2)?))
        })?;
        let v: Vec<_> = rows
            .filter_map(|r| r.ok())
            .filter_map(|(title, url, added)| {
                let url = http_url(&url?)?;
                let title = title.unwrap_or_default().trim().to_string();
                Some(Bookmark {
                    title: if title.is_empty() { url.clone() } else { title },
                    url,
                    added: added.and_then(unix_us_to_secs).unwrap_or(now),
                })
            })
            .collect();
        Ok(v)
    })
}

fn firefox_history(profile: &Path, now: u64) -> Result<Vec<HistoryEntry>, String> {
    with_db(&profile.join("places.sqlite"), |c| {
        let mut st = c.prepare(&format!(
            "SELECT url, title, last_visit_date, visit_count FROM moz_places WHERE last_visit_date IS NOT NULL AND hidden = 0 ORDER BY last_visit_date DESC LIMIT {HISTORY_LIMIT}"
        ))?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?, r.get::<_, Option<i64>>(3)?))
        })?;
        let v: Vec<_> = rows
            .filter_map(|r| r.ok())
            .filter_map(|(url, title, t, n)| {
                let url = http_url(&url)?;
                Some(HistoryEntry {
                    url,
                    title: title.unwrap_or_default(),
                    last: unix_us_to_secs(t).unwrap_or(now),
                    visits: n.unwrap_or(1).clamp(1, u32::MAX as i64) as u32,
                })
            })
            .collect();
        Ok(v)
    })
}

#[cfg(windows)]
fn dpapi_unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    if data.is_empty() || data.len() > u32::MAX as usize {
        return None;
    }
    // SAFETY: input blob points at `data` for the call; output buffer is
    // allocated by DPAPI, copied, wiped and released with LocalFree.
    unsafe {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(&input, None, None, None, None, 0, &mut out).ok()?;
        if out.pbData.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}

#[cfg(windows)]
fn chromium_passwords(browser: &str, profile: &Path, now: u64) -> Result<(Vec<Login>, usize), String> {
    let ls = local_state_path(browser, profile);
    let key: Result<Zeroizing<Vec<u8>>, String> = fs::read_to_string(&ls)
        .map_err(|e| format!("Local State nicht lesbar ({e})"))
        .and_then(|s| encrypted_key_from_local_state(&s))
        .and_then(|k| dpapi_unprotect(&k).map(Zeroizing::new).ok_or_else(|| "Schlüssel nicht entschlüsselbar".to_string()));
    let rows: Vec<(String, String, Vec<u8>)> = with_db(&profile.join("Login Data"), |c| {
        let mut st = c.prepare("SELECT origin_url, username_value, password_value FROM logins WHERE blacklisted_by_user = 0")?;
        let r = st.query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                r.get::<_, Option<Vec<u8>>>(2)?.unwrap_or_default(),
            ))
        })?;
        let v: Vec<_> = r.filter_map(|r| r.ok()).collect();
        Ok(v)
    })?;
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for (url, user, blob) in rows {
        let Some(origin) = origin_of(&url) else {
            skipped += 1;
            continue;
        };
        let pw: Option<String> = if blob.starts_with(b"v10") || blob.starts_with(b"v11") {
            key.as_ref().ok().and_then(|k| chromium_gcm_decrypt(k, &blob))
        } else if blob.starts_with(b"v20") || blob.is_empty() {
            None
        } else {
            dpapi_unprotect(&blob).and_then(|v| String::from_utf8(v).ok())
        };
        match pw {
            Some(p) if !p.is_empty() => out.push(Login { origin, username: user, password: p, added: now, source: browser.to_string() }),
            _ => skipped += 1,
        }
    }
    if out.is_empty() && skipped > 0 {
        if let Err(e) = key {
            return Err(e);
        }
    }
    Ok((out, skipped))
}

/// Cookies of a Chromium profile ("v10"/"v11" are decrypted; "v20" app-bound
/// ones can't be read by other programs and are counted as skipped).
#[cfg(windows)]
fn chromium_cookies(browser: &str, profile: &Path) -> Result<(Vec<CookieData>, usize), String> {
    let db = chromium_cookie_db(profile).ok_or("keine Cookie-Datenbank")?;
    let key: Option<Zeroizing<Vec<u8>>> = fs::read_to_string(local_state_path(browser, profile))
        .ok()
        .and_then(|s| encrypted_key_from_local_state(&s).ok())
        .and_then(|k| dpapi_unprotect(&k))
        .map(Zeroizing::new);
    type Row = (String, String, String, Vec<u8>, String, i64, bool, bool, i64);
    let (version, rows): (i64, Vec<Row>) = with_db(&db, |c| {
        let version: i64 = c
            .query_row("SELECT value FROM meta WHERE key = 'version'", [], |r| r.get::<_, String>(0))
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let mut st = c.prepare(
            "SELECT host_key, name, value, encrypted_value, path, expires_utc, is_secure, is_httponly, samesite FROM cookies",
        )?;
        let r = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                r.get::<_, Option<Vec<u8>>>(3)?.unwrap_or_default(),
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)? != 0,
                r.get::<_, i64>(7)? != 0,
                r.get::<_, i64>(8).unwrap_or(-1),
            ))
        })?;
        let v: Vec<Row> = r.filter_map(|r| r.ok()).collect();
        Ok((version, v))
    })?;
    let now = crate::vault::now_secs() as f64;
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for (host, name, plain, enc, path, exp, secure, http_only, ss) in rows {
        let (expires, session) = chromium_cookie_expiry(exp);
        if !session && expires < now {
            continue; // expired: not worth importing
        }
        let value = if !plain.is_empty() || enc.is_empty() {
            Some(plain)
        } else if enc.starts_with(b"v10") || enc.starts_with(b"v11") {
            key.as_ref()
                .and_then(|k| chromium_gcm_decrypt_bytes(k, &enc))
                .and_then(|p| chromium_cookie_plain(&p, version))
        } else {
            None
        };
        match value {
            Some(value) if !name.is_empty() || !value.is_empty() => out.push(CookieData {
                name,
                value,
                domain: host,
                path: if path.is_empty() { "/".into() } else { path },
                expires,
                http_only,
                secure,
                same_site: same_site_kind(ss),
                session,
            }),
            _ => skipped += 1,
        }
    }
    Ok((out, skipped))
}

#[cfg(not(windows))]
fn chromium_cookies(_browser: &str, _profile: &Path) -> Result<(Vec<CookieData>, usize), String> {
    Err("nur unter Windows".to_string())
}

/// Cookies of a Firefox(-fork) profile (stored unencrypted in cookies.sqlite).
fn firefox_cookies(profile: &Path) -> Result<(Vec<CookieData>, usize), String> {
    let now = crate::vault::now_secs() as f64;
    with_db(&profile.join("cookies.sqlite"), |c| {
        let mut st = c.prepare("SELECT host, name, value, path, expiry, isSecure, isHttpOnly, sameSite FROM moz_cookies")?;
        let r = st.query_map([], |r| {
            Ok(CookieData {
                domain: r.get::<_, String>(0)?,
                name: r.get::<_, String>(1)?,
                value: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                path: r.get::<_, Option<String>>(3)?.filter(|p| !p.is_empty()).unwrap_or_else(|| "/".into()),
                expires: firefox_cookie_expiry(r.get::<_, i64>(4)?),
                secure: r.get::<_, i64>(5)? != 0,
                http_only: r.get::<_, i64>(6)? != 0,
                same_site: same_site_kind(r.get::<_, i64>(7).unwrap_or(1)),
                session: false,
            })
        })?;
        let v: Vec<CookieData> = r.filter_map(|r| r.ok()).filter(|c| c.expires > now).collect();
        Ok((v, 0))
    })
}

#[cfg(not(windows))]
fn chromium_passwords(_browser: &str, _profile: &Path, _now: u64) -> Result<(Vec<Login>, usize), String> {
    Err("nur unter Windows".to_string())
}

// ----------------------------------------------------------------- commands

fn guard(app: &AppHandle, webview: &tauri::Webview) -> Result<(), String> {
    if webview.label() != "ui" {
        return Err("not allowed from this webview".to_string());
    }
    crate::vault::require_unlocked(app)
}

#[tauri::command]
pub async fn import_detect(app: AppHandle, webview: tauri::Webview) -> Result<Vec<Source>, String> {
    guard(&app, &webview)?;
    tauri::async_runtime::spawn_blocking(detect_sources)
        .await
        .map_err(|_| "Erkennung fehlgeschlagen".to_string())
}

/// Most cookies taken over per import.
const COOKIE_LIMIT: usize = 20_000;

fn run_blocking(
    app: &AppHandle,
    browser: &str,
    path: &str,
    bm: bool,
    hi: bool,
    pw: bool,
    ck: bool,
) -> Result<(ImportResult, Vec<CookieData>), String> {
    let src = detect_sources()
        .into_iter()
        .find(|s| s.browser == browser && s.path == path)
        .ok_or_else(|| "Unbekannte Importquelle".to_string())?;
    let dir = PathBuf::from(&src.path);
    let firefox = is_gecko(&src.browser);
    let now = crate::vault::now_secs();
    let mut res = ImportResult::default();

    if bm && src.bookmarks {
        let r = if firefox { firefox_bookmarks(&dir, now) } else { chromium_bookmarks(&dir, now) };
        match r.and_then(|items| crate::browsing::merge_bookmarks(app, items)) {
            Ok(n) => res.bookmarks = n,
            Err(e) => res.errors.push(format!("Lesezeichen: {e}")),
        }
    }
    if hi && src.history {
        let r = if firefox { firefox_history(&dir, now) } else { chromium_history(&dir, now) };
        match r.and_then(|items| crate::browsing::merge_history(app, items)) {
            Ok(n) => res.history = n,
            Err(e) => res.errors.push(format!("Verlauf: {e}")),
        }
    }
    if pw {
        if firefox {
            res.errors.push(format!("Passwörter: {} bitte per CSV-Export importieren", src.name));
        } else if !src.passwords {
            res.errors.push("Passwörter: keine Anmeldedaten gefunden".to_string());
        } else {
            match chromium_passwords(&src.browser, &dir, now) {
                Ok((items, skipped)) => {
                    res.passwords_skipped += skipped;
                    match crate::browsing::merge_logins(app, items) {
                        Ok(n) => res.passwords = n,
                        Err(e) => res.errors.push(format!("Passwörter: {e}")),
                    }
                }
                Err(e) => res.errors.push(format!("Passwörter: {e}")),
            }
        }
    }
    let mut cookies = Vec::new();
    if ck {
        if !src.cookies {
            res.errors.push("Cookies: keine Cookies gefunden".to_string());
        } else {
            let r = if firefox { firefox_cookies(&dir) } else { chromium_cookies(&src.browser, &dir) };
            match r {
                Ok((mut items, skipped)) => {
                    res.cookies_skipped += skipped + items.len().saturating_sub(COOKIE_LIMIT);
                    items.truncate(COOKIE_LIMIT);
                    cookies = items;
                }
                Err(e) => res.errors.push(format!("Cookies: {e}")),
            }
        }
    }
    Ok((res, cookies))
}

#[tauri::command]
pub async fn import_run(
    app: AppHandle,
    webview: tauri::Webview,
    browser: String,
    path: String,
    bookmarks: bool,
    history: bool,
    passwords: bool,
    cookies: bool,
) -> Result<ImportResult, String> {
    guard(&app, &webview)?;
    let app2 = app.clone();
    let (mut res, jar) =
        tauri::async_runtime::spawn_blocking(move || run_blocking(&app2, &browser, &path, bookmarks, history, passwords, cookies))
            .await
            .map_err(|_| "Import fehlgeschlagen".to_string())??;
    if !jar.is_empty() {
        let total = jar.len();
        match crate::browsing::put_profile_cookies(&app, jar).await {
            Ok(n) => {
                res.cookies = n;
                res.cookies_skipped += total - n.min(total);
            }
            Err(e) => res.errors.push(format!("Cookies: {e}")),
        }
    }
    Ok(res)
}

static PICKED_CSV: Mutex<Option<PathBuf>> = Mutex::new(None);
static PICKED_HTML: Mutex<Option<PathBuf>> = Mutex::new(None);

fn slot(kind: &str) -> Result<&'static Mutex<Option<PathBuf>>, String> {
    match kind {
        "csv" => Ok(&PICKED_CSV),
        "html" => Ok(&PICKED_HTML),
        _ => Err("Unbekannter Dateityp".to_string()),
    }
}

/// Only the file last chosen in the native dialog may be imported.
fn check_picked(kind: &str, path: &str) -> Result<PathBuf, String> {
    let g = slot(kind)?.lock().map_err(|_| "Interner Fehler".to_string())?;
    match g.as_ref() {
        Some(p) if p.to_string_lossy() == path => Ok(p.clone()),
        _ => Err("Datei nicht ausgewählt".to_string()),
    }
}

#[tauri::command]
pub async fn import_pick_file(app: AppHandle, webview: tauri::Webview, kind: String) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    guard(&app, &webview)?;
    let slot = slot(&kind)?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let b = app.dialog().file();
    let b = if kind == "csv" { b.add_filter("CSV", &["csv"]) } else { b.add_filter("HTML", &["html", "htm"]) };
    b.pick_file(move |p| {
        let _ = tx.send(p);
    });
    let picked = rx.await.map_err(|_| "cancelled".to_string())?;
    let path = picked.and_then(|p| p.into_path().ok());
    if let Some(p) = &path {
        *slot.lock().map_err(|_| "Interner Fehler".to_string())? = Some(p.clone());
    }
    Ok(path.map(|p| p.to_string_lossy().to_string()))
}

fn read_limited(p: &Path) -> Result<Zeroizing<Vec<u8>>, String> {
    use std::io::Read;
    let f = fs::File::open(p).map_err(|e| format!("Datei nicht lesbar ({e})"))?;
    if f.metadata().map_err(|e| e.to_string())?.len() > MAX_FILE {
        return Err("Datei zu groß (max. 20 MB)".to_string());
    }
    let mut buf = Zeroizing::new(Vec::new());
    f.take(MAX_FILE + 1).read_to_end(&mut buf).map_err(|e| format!("Datei nicht lesbar ({e})"))?;
    if buf.len() as u64 > MAX_FILE {
        return Err("Datei zu groß (max. 20 MB)".to_string());
    }
    Ok(buf)
}

/// Overwrites the file with zeros, then deletes it.
fn wipe_and_delete(p: &Path) -> Result<(), String> {
    use std::io::Write;
    let len = fs::metadata(p).map_err(|e| e.to_string())?.len();
    let mut f = fs::OpenOptions::new().write(true).open(p).map_err(|e| e.to_string())?;
    let zeros = [0u8; 8192];
    let mut left = len;
    while left > 0 {
        let n = left.min(zeros.len() as u64) as usize;
        f.write_all(&zeros[..n]).map_err(|e| e.to_string())?;
        left -= n as u64;
    }
    f.sync_all().map_err(|e| e.to_string())?;
    drop(f);
    fs::remove_file(p).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn import_csv(app: AppHandle, webview: tauri::Webview, path: String, delete_after: bool) -> Result<ImportResult, String> {
    guard(&app, &webview)?;
    let p = check_picked("csv", &path)?;
    tauri::async_runtime::spawn_blocking(move || {
        let data = read_limited(&p)?;
        let now = crate::vault::now_secs();
        let (items, skipped) = parse_csv_logins(&data, "csv", now)?;
        drop(data);
        let mut res = ImportResult { passwords_skipped: skipped, ..Default::default() };
        res.passwords = crate::browsing::merge_logins(&app, items)?;
        if delete_after {
            match wipe_and_delete(&p) {
                Ok(()) => {
                    if let Ok(mut g) = PICKED_CSV.lock() {
                        *g = None;
                    }
                }
                Err(e) => res.errors.push(format!("Datei konnte nicht gelöscht werden: {e}")),
            }
        }
        Ok(res)
    })
    .await
    .map_err(|_| "Import fehlgeschlagen".to_string())?
}

#[tauri::command]
pub async fn import_html(app: AppHandle, webview: tauri::Webview, path: String) -> Result<ImportResult, String> {
    guard(&app, &webview)?;
    let p = check_picked("html", &path)?;
    tauri::async_runtime::spawn_blocking(move || {
        let data = read_limited(&p)?;
        let html = String::from_utf8_lossy(&data).into_owned();
        let items = parse_netscape(&html, crate::vault::now_secs());
        let mut res = ImportResult::default();
        res.bookmarks = crate::browsing::merge_bookmarks(&app, items)?;
        Ok(res)
    })
    .await
    .map_err(|_| "Import fehlgeschlagen".to_string())?
}

// -------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromium_time() {
        assert_eq!(chromium_us_to_unix(13_300_000_000_000_000), Some(13_300_000_000 - 11_644_473_600));
        assert_eq!(chromium_us_to_unix(0), None);
        assert_eq!(chromium_us_to_unix(1_000_000), None);
        assert_eq!(unix_us_to_secs(1_700_000_000_000_000), Some(1_700_000_000));
        assert_eq!(normalize_secs(1_700_000_000_000), 1_700_000_000);
    }

    #[test]
    fn origins() {
        assert_eq!(origin_of("https://Example.com:8443/a?b#c").as_deref(), Some("https://example.com:8443"));
        assert_eq!(origin_of("http://a.b/x").as_deref(), Some("http://a.b"));
        assert_eq!(origin_of("https://a.b:443/").as_deref(), Some("https://a.b"));
        assert_eq!(origin_of("ftp://a.b"), None);
        assert_eq!(origin_of("android://x@y"), None);
        assert_eq!(origin_of("junk"), None);
    }

    #[test]
    fn netscape() {
        let html = r#"<DL><p><DT><A HREF="https://a.example/?x=1&amp;y=2" ADD_DATE="1700000000" ICON="data:x">Tom &amp; <b>Jerry</b> &#39;s</A>
<DT><a add_date='1600000000' class="x" href='http://b.example/'>B</a>
<DT><A HREF="javascript:alert(1)">bad</A><DT><A HREF="https://c.example/">  </A><abbr>x</abbr>"#;
        let v = parse_netscape(html, 5);
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].url, "https://a.example/?x=1&y=2");
        assert_eq!(v[0].title, "Tom & Jerry 's");
        assert_eq!(v[0].added, 1_700_000_000);
        assert_eq!(v[1].url, "http://b.example/");
        assert_eq!(v[1].added, 1_600_000_000);
        assert_eq!(v[2].title, "https://c.example/");
        assert_eq!(v[2].added, 5);
    }

    #[test]
    fn csv_columns_and_parse() {
        let h = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(detect_columns(&h(&["name", "url", "username", "password", "note"])), (Some(1), Some(2), Some(3)));
        assert_eq!(detect_columns(&h(&["Login_URI", "Login_Username", "Login_Password"])), (Some(0), Some(1), Some(2)));
        let csv = "\u{feff}name,url,username,password,note\nA,https://x.example/login,bob,\"p,w\",\nB,android://foo,u,pw,\nC,https://y.example,u,,\nD,https://z.example,u2,pw2\n";
        let (l, skipped) = parse_csv_logins(csv.as_bytes(), "csv", 9).unwrap();
        assert_eq!(skipped, 2);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].origin, "https://x.example");
        assert_eq!(l[0].password, "p,w");
        assert_eq!(l[1].username, "u2");
        assert!(parse_csv_logins(b"a,b\n1,2\n", "csv", 0).is_err());
        let bw = "login_uri,login_username,login_password\n\"androidapp://x\nhttps://w.example/a\",me,pw\n";
        let (l, s) = parse_csv_logins(bw.as_bytes(), "csv", 0).unwrap();
        assert_eq!((l.len(), s), (1, 0));
        assert_eq!(l[0].origin, "https://w.example");
    }

    #[test]
    fn chromium_json_walk() {
        let v: Value = serde_json::from_str(
            r#"{"roots":{"bookmark_bar":{"type":"folder","children":[
              {"type":"url","name":"A","url":"https://a.example/","date_added":"13300000000000000"},
              {"type":"folder","children":[{"type":"url","name":"","url":"http://b.example/","date_added":"x"}]}]},
              "other":{"type":"folder","children":[{"type":"url","name":"J","url":"javascript:1"}]},
              "sync_transaction_version":"1"}}"#,
        )
        .unwrap();
        let b = chromium_bookmarks_from_json(&v, 7);
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].added, 13_300_000_000 - 11_644_473_600);
        assert_eq!(b[1].title, "http://b.example/");
        assert_eq!(b[1].added, 7);
    }

    #[test]
    fn crypto_helpers() {
        use aes_gcm::aead::{Aead, KeyInit};
        use aes_gcm::{Aes256Gcm, Nonce};
        let key = [7u8; 32];
        let nonce = [3u8; 12];
        let ct = Aes256Gcm::new_from_slice(&key).unwrap().encrypt(Nonce::from_slice(&nonce), b"secret".as_slice()).unwrap();
        let mut blob = b"v10".to_vec();
        blob.extend_from_slice(&nonce);
        blob.extend_from_slice(&ct);
        assert_eq!(chromium_gcm_decrypt(&key, &blob).as_deref(), Some("secret"));
        assert_eq!(chromium_gcm_decrypt(&[1u8; 32], &blob), None);
        assert_eq!(chromium_gcm_decrypt(&key, b"v10short"), None);
        let ls = r#"{"os_crypt":{"encrypted_key":"RFBBUEkxMjM="}}"#; // "DPAPI123"
        assert_eq!(encrypted_key_from_local_state(ls).unwrap(), b"123");
        assert!(encrypted_key_from_local_state("{}").is_err());
    }

    #[test]
    fn cookie_helpers() {
        assert_eq!(chromium_cookie_expiry(0), (-1.0, true));
        assert_eq!(chromium_cookie_expiry(13_350_000_000_000_000), (1_705_526_400.0, false));
        assert_eq!(firefox_cookie_expiry(1_800_000_000), 1_800_000_000.0);
        assert_eq!(firefox_cookie_expiry(1_800_000_000_000), 1_800_000_000.0);
        assert_eq!((same_site_kind(-1), same_site_kind(0), same_site_kind(2)), (1, 0, 2));
        let mut plain = vec![7u8; 32];
        plain.extend_from_slice(b"abc");
        assert_eq!(chromium_cookie_plain(&plain, 24).as_deref(), Some("abc"));
        assert_eq!(chromium_cookie_plain(b"abc", 23).as_deref(), Some("abc"));
        assert_eq!(chromium_cookie_plain(b"abc", 24), None);
    }
}
