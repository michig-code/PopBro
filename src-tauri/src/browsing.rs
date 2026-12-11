//! Typical browser settings, history and saved passwords.
//!
//! Everything lives in the encrypted store (vault.rs): preferences under
//! `settings["prefs"]`, plus `history` and `logins`. Private windows read the
//! preferences (search engine, zoom) but never write history.
//!
//! Hooks used by lib.rs: `on_tab_created` (zoom + site permissions),
//! `download_target` (download folder), `start_autolock` (idle lock) and
//! `on_exit` (clear history on exit).

use serde::Serialize;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Manager, Webview};

use crate::vault::{self, Bookmark, HistoryEntry, Login};

/// Most history entries kept (oldest are dropped).
const HISTORY_MAX: usize = 20_000;
const PREFS: &str = "prefs";

pub const SEARCH_ENGINES: [&str; 8] = ["duckduckgo", "google", "bing", "brave", "startpage", "ecosia", "qwant", "custom"];
const PERMS: [&str; 5] = ["perm_camera", "perm_microphone", "perm_geolocation", "perm_notifications", "perm_clipboard"];

fn only_main(webview: &Webview) -> Result<(), String> {
    if webview.label() == "ui" {
        Ok(())
    } else {
        Err("not allowed from this webview".into())
    }
}

fn only_ui(webview: &Webview) -> Result<(), String> {
    crate::winctx::WinCtx::from_ui(webview.label())
        .map(|_| ())
        .ok_or_else(|| "not allowed from this webview".to_string())
}

/* ---------------------------------------------------------------- prefs */

fn is_web_url(s: &str) -> bool {
    tauri::Url::parse(s).map(|u| matches!(u.scheme(), "http" | "https")).unwrap_or(false)
}

/// Check one preference; returns the value to store (`Null` = reset to default).
fn validate(key: &str, v: &Value) -> Result<Value, String> {
    let bad = || Err(format!("Ungültiger Wert für {key}"));
    if v.is_null() {
        return Ok(Value::Null);
    }
    match key {
        "search_engine" => match v.as_str() {
            Some(s) if SEARCH_ENGINES.contains(&s) => Ok(v.clone()),
            _ => bad(),
        },
        "search_custom" => match v.as_str() {
            Some("") => Ok(Value::Null),
            Some(s) if s.len() <= 500 && s.contains("%s") && is_web_url(&s.replace("%s", "x")) => Ok(v.clone()),
            _ => Err("Die Such-Adresse muss mit https:// beginnen und %s enthalten".into()),
        },
        "startup" => match v.as_str() {
            Some("newtab" | "restore" | "home") => Ok(v.clone()),
            _ => bad(),
        },
        "home_url" => match v.as_str() {
            Some("") => Ok(Value::Null),
            Some(s) if s.len() <= 2000 && is_web_url(s) => Ok(v.clone()),
            _ => Err("Die Startseite muss eine http(s)-Adresse sein".into()),
        },
        "download_dir" => match v.as_str() {
            Some("") => Ok(Value::Null),
            Some(s) if std::path::Path::new(s).is_absolute() && std::path::Path::new(s).is_dir() => Ok(v.clone()),
            _ => Err("Ordner nicht gefunden".into()),
        },
        "zoom" => match v.as_f64() {
            Some(z) if (0.25..=3.0).contains(&z) => Ok(json!((z * 100.0).round() / 100.0)),
            _ => bad(),
        },
        "autolock_min" => match v.as_u64() {
            Some(m) if m <= 240 => Ok(json!(m)),
            _ => bad(),
        },
        "history_enabled" | "clear_history_on_exit" => {
            v.as_bool().map(Value::Bool).ok_or(()).or_else(|_| bad())
        }
        k if PERMS.contains(&k) => match v.as_str() {
            Some("ask" | "allow" | "block") => Ok(v.clone()),
            _ => bad(),
        },
        "last_session" => match v.as_array() {
            Some(a) if a.len() <= 60 && a.iter().all(|u| u.as_str().is_some_and(|s| s.len() <= 4000 && is_web_url(s))) => {
                Ok(v.clone())
            }
            _ => bad(),
        },
        _ => Err(format!("Unbekannte Einstellung: {key}")),
    }
}

fn prefs(app: &AppHandle) -> Map<String, Value> {
    match vault::setting_json(app, PREFS) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

pub fn pref(app: &AppHandle, key: &str) -> Option<Value> {
    prefs(app).remove(key)
}

fn pref_str(app: &AppHandle, key: &str) -> Option<String> {
    pref(app, key).and_then(|v| v.as_str().map(str::to_string))
}

#[tauri::command]
pub async fn settings_get(app: AppHandle, webview: Webview) -> Result<Value, String> {
    only_ui(&webview)?;
    vault::require_unlocked(&app)?;
    let mut p = prefs(&app);
    if webview.label() != "ui" {
        p.remove("last_session"); // private windows don't need the open tabs of the normal one
    }
    Ok(Value::Object(p))
}

/// Merge `patch` into the preferences (each key validated). Returns all prefs.
#[tauri::command]
pub async fn settings_set(app: AppHandle, webview: Webview, patch: Map<String, Value>) -> Result<Value, String> {
    only_main(&webview)?;
    let mut checked = Vec::new();
    for (k, v) in &patch {
        checked.push((k.clone(), validate(k, v)?));
    }
    let mut p = prefs(&app);
    for (k, v) in checked {
        if v.is_null() {
            p.remove(&k);
        } else {
            p.insert(k, v);
        }
    }
    vault::set_setting_json(&app, PREFS, Value::Object(p.clone()))?;
    if patch.contains_key("zoom") {
        let z = p.get("zoom").and_then(Value::as_f64).unwrap_or(1.0);
        for (label, wv) in app.webviews() {
            if label.starts_with("tab-") || label.starts_with("ptab-") {
                let _ = wv.set_zoom(z);
            }
        }
    }
    Ok(Value::Object(p))
}

/// Native folder picker for the download folder.
#[tauri::command]
pub async fn settings_pick_folder(app: AppHandle, webview: Webview) -> Result<Option<String>, String> {
    only_main(&webview)?;
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |p| {
        let _ = tx.send(p);
    });
    let picked = rx.await.map_err(|_| "cancelled".to_string())?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().to_string()))
}

/// Default download folder of the system (shown when none is set).
#[tauri::command]
pub async fn settings_default_download_dir(app: AppHandle) -> Option<String> {
    app.path().download_dir().ok().map(|p| p.to_string_lossy().to_string())
}

/* -------------------------------------------------------------- history */

fn keep_url(u: &str) -> bool {
    is_web_url(u) && u.len() <= 4000
}

#[tauri::command]
pub async fn history_add(app: AppHandle, webview: Webview, url: String, title: String) -> Result<(), String> {
    only_main(&webview)?; // private windows never record
    if !keep_url(&url) || pref(&app, "history_enabled").and_then(|v| v.as_bool()) == Some(false) {
        return Ok(());
    }
    let title: String = title.trim().chars().take(300).collect();
    let now = vault::now_secs();
    vault::with_store_deferred(&app, |s| {
        let mut e = match s.history.iter().position(|h| h.url == url) {
            Some(i) => s.history.remove(i),
            None => HistoryEntry { url: url.clone(), title: String::new(), last: now, visits: 0 },
        };
        // the title event of the same visit only updates the entry
        if now.saturating_sub(e.last) > 30 || e.visits == 0 {
            e.visits = e.visits.saturating_add(1);
        }
        e.last = now;
        if !title.is_empty() {
            e.title = title;
        }
        s.history.insert(0, e);
        s.history.truncate(HISTORY_MAX);
    })
}

#[derive(Serialize)]
pub struct HistoryPage {
    items: Vec<HistoryEntry>,
    total: usize,
}

fn matches(q: &str, fields: &[&str]) -> bool {
    q.is_empty() || fields.iter().any(|f| f.to_lowercase().contains(q))
}

#[tauri::command]
pub async fn history_list(
    app: AppHandle,
    webview: Webview,
    query: String,
    offset: usize,
    limit: usize,
) -> Result<HistoryPage, String> {
    only_main(&webview)?;
    let q = query.trim().to_lowercase();
    vault::with_store(&app, false, |s| {
        let hits: Vec<&HistoryEntry> = s.history.iter().filter(|h| matches(&q, &[&h.url, &h.title])).collect();
        HistoryPage {
            total: hits.len(),
            items: hits.into_iter().skip(offset).take(limit.min(500)).cloned().collect(),
        }
    })
}

#[tauri::command]
pub async fn history_remove(app: AppHandle, webview: Webview, url: String) -> Result<(), String> {
    only_main(&webview)?;
    vault::with_store(&app, true, |s| s.history.retain(|h| h.url != url))
}

fn clear_history_since(app: &AppHandle, since: u64) -> Result<(), String> {
    vault::with_store(app, true, |s| s.history.retain(|h| since > 0 && h.last < since))
}

/// Clear browsing data. `since`: unix seconds, 0 = everything.
#[tauri::command]
pub async fn browsing_clear(
    app: AppHandle,
    webview: Webview,
    history: bool,
    cookies: bool,
    cache: bool,
    since: u64,
) -> Result<(), String> {
    only_main(&webview)?;
    vault::require_unlocked(&app)?;
    if history {
        clear_history_since(&app, since)?;
    }
    if cookies || cache {
        clear_profile_data(&app, cookies, cache, since).await?;
    }
    crate::diag::log(format!("browsing data cleared (history {history}, cookies {cookies}, cache {cache}, since {since})"));
    Ok(())
}

/// A webview on the normal (encrypted) profile: any open normal tab, else a
/// hidden helper tab ("tab-0", closed by the caller when `true` is returned).
#[cfg(windows)]
async fn profile_webview(app: &AppHandle) -> Result<(Webview, bool), String> {
    let ctx = crate::winctx::WinCtx::main();
    if let Some(w) = app.webviews().into_iter().find(|(l, _)| ctx.tab_id(l).is_some_and(|id| id > 0)).map(|(_, w)| w) {
        return Ok((w, false));
    }
    let _one = crate::create_lock(app).await;
    if let Some(w) = app.get_webview(&ctx.tab_label(0)) {
        return Ok((w, false)); // another helper is still running
    }
    let url = tauri::Url::parse("about:blank").unwrap();
    let w = crate::create_tab_webview(app, &ctx, 0, url)?;
    let _ = w.hide();
    Ok((w, true))
}

/// Cookies / site data / cache live in the WebView2 profile: cleared through
/// any webview on it.
async fn clear_profile_data(app: &AppHandle, cookies: bool, cache: bool, since: u64) -> Result<(), String> {
    #[cfg(windows)]
    {
        let (wv, helper) = profile_webview(app).await?;
        let res = win::clear(&wv, cookies, cache, since as f64).await;
        if helper {
            let _ = wv.close();
        }
        res
    }
    #[cfg(not(windows))]
    {
        let _ = (app, cookies, cache, since);
        Ok(())
    }
}

/// Imported cookies into the normal profile (encrypted with it at lock).
pub(crate) async fn put_profile_cookies(app: &AppHandle, cookies: Vec<crate::private_rules::CookieData>) -> Result<usize, String> {
    vault::require_unlocked(app)?;
    #[cfg(windows)]
    {
        let (wv, helper) = profile_webview(app).await?;
        let mut n = 0;
        let mut res = Ok(());
        for chunk in cookies.chunks(400) {
            match crate::private::win::put_cookies(&wv, chunk.to_vec()).await {
                Ok(k) => n += k,
                Err(e) => {
                    res = Err(e);
                    break;
                }
            }
        }
        if helper {
            let _ = wv.close();
        }
        res.map(|_| n)
    }
    #[cfg(not(windows))]
    {
        let _ = cookies;
        Err("nur unter Windows".into())
    }
}

/* ------------------------------------------------------------ passwords */

#[derive(Serialize)]
pub struct LoginView {
    origin: String,
    username: String,
    password: String,
    added: u64,
    source: String,
}

#[tauri::command]
pub async fn logins_list(app: AppHandle, webview: Webview, query: String) -> Result<Vec<LoginView>, String> {
    only_main(&webview)?;
    let q = query.trim().to_lowercase();
    vault::with_store(&app, false, |s| {
        let mut v: Vec<LoginView> = s
            .logins
            .iter()
            .filter(|l| matches(&q, &[&l.origin, &l.username]))
            .map(|l| LoginView {
                origin: l.origin.clone(),
                username: l.username.clone(),
                password: l.password.clone(),
                added: l.added,
                source: l.source.clone(),
            })
            .collect();
        v.sort_by(|a, b| a.origin.cmp(&b.origin).then(a.username.cmp(&b.username)));
        v
    })
}

fn origin_of(url: &str) -> Result<String, String> {
    let u = tauri::Url::parse(url)
        .or_else(|_| tauri::Url::parse(&format!("https://{url}")))
        .map_err(|_| "Ungültige Adresse".to_string())?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err("Ungültige Adresse".into());
    }
    Ok(u.origin().ascii_serialization())
}

#[tauri::command]
pub async fn login_save(
    app: AppHandle,
    webview: Webview,
    origin: String,
    username: String,
    password: String,
) -> Result<(), String> {
    only_main(&webview)?;
    let origin = origin_of(origin.trim())?;
    if password.is_empty() || password.len() > 4000 || username.len() > 500 {
        return Err("Passwort fehlt".into());
    }
    vault::with_store(&app, true, |s| {
        match s.logins.iter_mut().find(|l| l.origin == origin && l.username == username) {
            Some(l) => l.password = password,
            None => s.logins.push(Login { origin, username, password, added: vault::now_secs(), source: "manual".into() }),
        }
    })
}

#[tauri::command]
pub async fn login_remove(app: AppHandle, webview: Webview, origin: String, username: String) -> Result<(), String> {
    only_main(&webview)?;
    vault::with_store(&app, true, |s| s.logins.retain(|l| !(l.origin == origin && l.username == username)))
}

/* ------------------------------------------------- merging (for import) */

pub(crate) fn merge_bookmarks(app: &AppHandle, items: Vec<Bookmark>) -> Result<usize, String> {
    vault::with_store(app, true, |s| {
        let mut n = 0;
        for mut b in items {
            let Ok(url) = vault::normalize_url(&b.url) else { continue };
            if s.bookmarks.iter().any(|x| x.url == url) {
                continue;
            }
            b.title = b.title.trim().chars().take(300).collect();
            if b.title.is_empty() {
                b.title = url.clone();
            }
            b.url = url;
            s.bookmarks.push(b);
            n += 1;
        }
        n
    })
}

pub(crate) fn merge_history(app: &AppHandle, items: Vec<HistoryEntry>) -> Result<usize, String> {
    vault::with_store(app, true, |s| {
        let mut n = 0;
        for h in items.into_iter().filter(|h| keep_url(&h.url)) {
            match s.history.iter_mut().find(|x| x.url == h.url) {
                Some(x) => {
                    x.visits = x.visits.max(h.visits);
                    if h.last > x.last {
                        x.last = h.last;
                    }
                    if x.title.is_empty() {
                        x.title = h.title;
                    }
                }
                None => {
                    s.history.push(HistoryEntry { title: h.title.chars().take(300).collect(), ..h });
                    n += 1;
                }
            }
        }
        s.history.sort_by(|a, b| b.last.cmp(&a.last));
        s.history.truncate(HISTORY_MAX);
        n
    })
}

pub(crate) fn merge_logins(app: &AppHandle, items: Vec<Login>) -> Result<usize, String> {
    vault::with_store(app, true, |s| {
        let mut n = 0;
        for l in items {
            if l.password.is_empty() || s.logins.iter().any(|x| x.origin == l.origin && x.username == l.username) {
                continue;
            }
            s.logins.push(l);
            n += 1;
        }
        n
    })
}

/* ------------------------------------------------------------------ hooks */

/// New tab webview: default zoom + site permission policy.
pub fn on_tab_created(app: &AppHandle, webview: &Webview) {
    if let Some(z) = pref(app, "zoom").and_then(|v| v.as_f64()) {
        if (z - 1.0).abs() > f64::EPSILON {
            let _ = webview.set_zoom(z);
        }
    }
    #[cfg(windows)]
    {
        let app = app.clone();
        let label = webview.label().to_string();
        let res = webview.with_webview(move |w| {
            if let Err(e) = win::hook_permissions(&app, &w) {
                crate::diag::log(format!("permissions hook failed for {label}: {e}"));
            }
        });
        if let Err(e) = res {
            crate::diag::log(format!("permissions: with_webview failed: {e}"));
        }
    }
}

/// Permission policy for one kind ("ask" = WebView2's own prompt).
pub fn permission_policy(app: &AppHandle, key: &str) -> String {
    pref_str(app, key).unwrap_or_else(|| "ask".into())
}

/// Where a download goes: the chosen folder (if set) with WebView2's file name.
pub fn download_target(app: &AppHandle, proposed: &std::path::Path) -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(pref_str(app, "download_dir")?);
    if !dir.is_dir() {
        return None;
    }
    let name = proposed.file_name()?;
    let mut target = dir.join(name);
    // don't overwrite: "file (1).ext", "file (2).ext", …
    let stem = target.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = target.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut i = 1;
    while target.exists() && i < 1000 {
        target = dir.join(format!("{stem} ({i}){ext}"));
        i += 1;
    }
    Some(target)
}

/// Lock the vault after the configured idle time (no keyboard/mouse input).
pub fn start_autolock(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(15));
        if !vault::is_unlocked(&app) {
            continue;
        }
        let Some(min) = pref(&app, "autolock_min").and_then(|v| v.as_u64()).filter(|m| *m > 0) else { continue };
        if idle_secs() >= min * 60 {
            crate::diag::log(format!("auto-lock after {min} min idle"));
            if let Err(e) = vault::lock_now(&app) {
                crate::diag::log(format!("auto-lock failed: {e}"));
            }
        }
    });
}

#[cfg(windows)]
fn idle_secs() -> u64 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if !GetLastInputInfo(&mut info).as_bool() {
            return 0;
        }
        (GetTickCount().wrapping_sub(info.dwTime) / 1000) as u64
    }
}

#[cfg(not(windows))]
fn idle_secs() -> u64 {
    0
}

/// Exit (main window closing, still unlocked): optional history wipe.
pub fn on_exit(app: &AppHandle) {
    if pref(app, "clear_history_on_exit").and_then(|v| v.as_bool()) == Some(true) {
        if let Err(e) = clear_history_since(app, 0) {
            crate::diag::log(format!("clear history on exit failed: {e}"));
        }
    }
}

#[cfg(windows)]
mod win {
    use std::sync::{Arc, Mutex};

    use tauri::webview::PlatformWebview;
    use tauri::{AppHandle, Webview};
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{ClearBrowsingDataCompletedHandler, PermissionRequestedEventHandler};
    use windows::core::Interface;

    pub fn hook_permissions(app: &AppHandle, w: &PlatformWebview) -> windows::core::Result<()> {
        unsafe {
            let core = w.controller().CoreWebView2()?;
            let app = app.clone();
            let handler = PermissionRequestedEventHandler::create(Box::new(move |_sender, args| {
                crate::diag::main_op("PermissionRequested");
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
                args.PermissionKind(&mut kind)?;
                let key = match kind {
                    COREWEBVIEW2_PERMISSION_KIND_CAMERA => "perm_camera",
                    COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "perm_microphone",
                    COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "perm_geolocation",
                    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "perm_notifications",
                    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "perm_clipboard",
                    _ => return Ok(()),
                };
                let state = match super::permission_policy(&app, key).as_str() {
                    "allow" => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                    "block" => COREWEBVIEW2_PERMISSION_STATE_DENY,
                    _ => return Ok(()), // WebView2 asks the user
                };
                args.SetState(state)
            }));
            let mut token = 0i64;
            core.add_PermissionRequested(&handler, &mut token)?;
        }
        Ok(())
    }

    pub async fn clear(wv: &Webview, cookies: bool, cache: bool, since: f64) -> Result<(), String> {
        let mut kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(0);
        if cookies {
            kinds = kinds | COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE;
        }
        if cache {
            kinds = kinds | COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE;
        }
        let end = crate::vault::now_secs() as f64 + 60.0;
        let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
        let tx = Arc::new(Mutex::new(Some(tx)));
        wv.with_webview(move |w| {
            let tx2 = tx.clone();
            let run = || -> windows::core::Result<()> {
                unsafe {
                    let core = w.controller().CoreWebView2()?;
                    let profile = core.cast::<ICoreWebView2_13>()?.Profile()?.cast::<ICoreWebView2Profile2>()?;
                    let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |hr| {
                        if let Some(tx) = tx2.lock().unwrap().take() {
                            let _ = tx.send(hr.map_err(|e| e.to_string()));
                        }
                        Ok(())
                    }));
                    profile.ClearBrowsingDataInTimeRange(kinds, since, end, &handler)
                }
            };
            if let Err(e) = run() {
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(Err(e.to_string()));
                }
            }
        })
        .map_err(|e| e.to_string())?;
        rx.await.map_err(|_| "clear callback dropped".to_string())?
    }
}

/// Open the download folder (chosen one or the system default) in Explorer.
#[tauri::command]
pub async fn download_show(app: AppHandle, webview: Webview) -> Result<(), String> {
    only_ui(&webview)?;
    let dir = pref_str(&app, "download_dir")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| app.path().download_dir().ok())
        .ok_or("Kein Download-Ordner")?;
    #[cfg(windows)]
    let prog = "explorer.exe";
    #[cfg(not(windows))]
    let prog = "xdg-open";
    std::process::Command::new(prog).arg(&dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}
