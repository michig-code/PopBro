//! Tor helpers without tauri deps (unit-tested): where to get the official
//! Tor Expert Bundle, how to verify it (OpenPGP signature of the Tor Browser
//! Developers key + SHA-256 from the signed sums file), torrc generation,
//! bootstrap log parsing and the bits of the control protocol we speak.

use std::path::Path;

use sha2::{Digest, Sha256};

/// Tor Browser Developers (signing key) <torbrowser@torproject.org>.
/// The bundle's `.asc` must be made by this primary key or one of its
/// signing subkeys (bound by a valid binding signature).
pub const TOR_SIGNING_KEY_FPR: &str = "EF6E286DDA85EA2A4BA7DE684E2C6E8793298290";

/// Current stable version (same release train as Tor Browser).
pub const VERSION_URL: &str = "https://aus1.torproject.org/torbrowser/update_3/release/download-windows-x86_64.json";

/// Where the public key is fetched from (its fingerprint is pinned above,
/// so the source does not need to be trusted): Tor's Web Key Directory
/// entry for torbrowser@torproject.org, then keys.openpgp.org.
pub const KEY_URLS: [&str; 2] = [
    "https://openpgpkey.torproject.org/.well-known/openpgpkey/torproject.org/hu/kounek7zrdx745qydx6p59t9mqjpuhdf",
    "https://keys.openpgp.org/vks/v1/by-fingerprint/EF6E286DDA85EA2A4BA7DE684E2C6E8793298290",
];

/// Download bases, tried in order (dist only keeps current releases).
pub const DIST_BASES: [&str; 2] = [
    "https://dist.torproject.org/torbrowser",
    "https://archive.torproject.org/tor-package-archive/torbrowser",
];

pub const SUMS_FILE: &str = "sha256sums-signed-build.txt";

pub fn bundle_name(version: &str) -> String {
    format!("tor-expert-bundle-windows-x86_64-{version}.tar.gz")
}

/// Release versions look like "16.0.4" / "15.0a3"; anything else is refused
/// (the string ends up in URLs and paths).
pub fn valid_version(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 24
        && v.as_bytes()[0].is_ascii_digit()
        && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
        && !v.contains("..")
}

/// `{"version": "16.0.4", ...}` of download-windows-x86_64.json.
pub fn parse_version_json(body: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| format!("Versionsinfo: {e}"))?;
    let ver = v.get("version").and_then(|x| x.as_str()).ok_or("Versionsinfo: keine Version")?;
    if !valid_version(ver) {
        return Err("Versionsinfo: ungültige Version".into());
    }
    Ok(ver.to_string())
}

/// URLs of (bundle, bundle.asc, sums) below one base.
pub fn bundle_urls(base: &str, version: &str) -> (String, String, String) {
    let b = bundle_name(version);
    (format!("{base}/{version}/{b}"), format!("{base}/{version}/{b}.asc"), format!("{base}/{version}/{SUMS_FILE}"))
}

/// SHA-256 (lower hex) listed for `name` in a sha256sums file
/// (`<hex>  <name>` or `<hex> *<name>`).
pub fn sha256_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (hash, file) = l.trim().split_once(char::is_whitespace)?;
        let file = file.trim_start().trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Unpack the (verified) bundle into `dest`: only regular files and dirs,
/// no absolute paths / `..` (tar's `unpack_in` refuses those). Returns the
/// path of tor.exe.
pub fn extract_bundle(tar_gz: &[u8], dest: &Path) -> Result<std::path::PathBuf, String> {
    let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(tar_gz));
    let mut exe = None;
    for e in ar.entries().map_err(|e| format!("Archiv: {e}"))? {
        let mut e = e.map_err(|e| format!("Archiv: {e}"))?;
        if !matches!(e.header().entry_type(), tar::EntryType::Regular | tar::EntryType::Directory) {
            continue;
        }
        let rel = e.path().map_err(|e| format!("Archiv: {e}"))?.into_owned();
        if !e.unpack_in(dest).map_err(|e| format!("Entpacken: {e}"))? {
            return Err(format!("Archiv: unsicherer Pfad {}", rel.display()));
        }
        if rel.file_name().is_some_and(|n| n.eq_ignore_ascii_case("tor.exe")) {
            exe = Some(dest.join(&rel));
        }
    }
    exe.ok_or_else(|| "Archiv: tor.exe fehlt".to_string())
}

/* ------------------------------------------------------------- OpenPGP */

fn parse_key(bytes: &[u8]) -> Result<pgp::composed::SignedPublicKey, String> {
    use pgp::composed::{Deserializable, SignedPublicKey};
    let armored = bytes.windows(10).take(512).any(|w| w == b"-----BEGIN");
    let key = if armored {
        SignedPublicKey::from_armor_single(bytes).map(|(k, _)| k)
    } else {
        SignedPublicKey::from_bytes(bytes)
    };
    key.map_err(|e| format!("Signaturschlüssel unlesbar: {e}"))
}

/// Verify a detached signature (armored or binary) over `data` with the
/// key in `key_bytes`, whose primary fingerprint must equal `pinned_fpr`.
/// Returns the fingerprint of the (sub)key that made the signature.
pub fn verify_detached(key_bytes: &[u8], sig_bytes: &[u8], data: &[u8], pinned_fpr: &str) -> Result<String, String> {
    use pgp::composed::{Deserializable, DetachedSignature};
    use pgp::types::KeyDetails;
    let key = parse_key(key_bytes)?;
    let fpr = format!("{:X}", key.fingerprint());
    if !fpr.eq_ignore_ascii_case(pinned_fpr) {
        return Err(format!("falscher Signaturschlüssel ({fpr})"));
    }
    let sig = if sig_bytes.starts_with(b"-----BEGIN") {
        DetachedSignature::from_armor_single(sig_bytes).map(|(s, _)| s)
    } else {
        DetachedSignature::from_bytes(sig_bytes)
    }
    .map_err(|e| format!("Signatur unlesbar: {e}"))?;
    if sig.verify(&key, data).is_ok() {
        return Ok(fpr);
    }
    for sub in &key.public_subkeys {
        // the subkey must be bound to the pinned primary key and allowed to sign
        let bound = sub.signatures.iter().any(|b| {
            b.key_flags().sign()
                && b.verify_subkey_binding(&key.primary_key, &sub.key).is_ok()
                && b.embedded_signature().is_some_and(|back| back.verify_primary_key_binding(&sub.key, &key.primary_key).is_ok())
        });
        if bound && sig.verify(&sub.key, data).is_ok() {
            return Ok(format!("{:X}", sub.key.fingerprint()));
        }
    }
    Err("Signatur ungültig".into())
}

/* --------------------------------------------------------------- torrc */

pub struct TorConfig<'a> {
    pub socks_port: u16,
    pub control_port: u16,
    pub data_dir: &'a Path,
    pub cookie_file: &'a Path,
    pub geoip: Option<&'a Path>,
    pub geoip6: Option<&'a Path>,
    /// Tor exits by itself when this process (PopBro) is gone.
    pub owner_pid: u32,
}

/// Quoted torrc value (escapes are only processed inside quotes, so
/// Windows paths with spaces or '#' stay intact).
pub fn torrc_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn torrc(c: &TorConfig) -> String {
    let p = |p: &Path| torrc_quote(&p.to_string_lossy());
    let mut s = String::new();
    s.push_str("# generated by PopBro, rewritten on every start\n");
    s.push_str(&format!("SocksPort 127.0.0.1:{} IsolateSOCKSAuth\n", c.socks_port));
    s.push_str(&format!("ControlPort 127.0.0.1:{}\n", c.control_port));
    s.push_str("CookieAuthentication 1\n");
    s.push_str(&format!("CookieAuthFile {}\n", p(c.cookie_file)));
    s.push_str(&format!("DataDirectory {}\n", p(c.data_dir)));
    s.push_str("ClientOnly 1\n");
    s.push_str("AvoidDiskWrites 1\n");
    s.push_str("Log notice stdout\n");
    if let Some(g) = c.geoip {
        s.push_str(&format!("GeoIPFile {}\n", p(g)));
    }
    if let Some(g) = c.geoip6 {
        s.push_str(&format!("GeoIPv6File {}\n", p(g)));
    }
    s.push_str(&format!("__OwningControllerProcess {}\n", c.owner_pid));
    s
}

/* ----------------------------------------------------------- bootstrap */

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bootstrap {
    pub percent: u8,
    pub tag: String,
    pub summary: String,
}

/// `... [notice] Bootstrapped 45% (loading_descriptors): Loading relay descriptors`
pub fn parse_bootstrap(line: &str) -> Option<Bootstrap> {
    let rest = &line[line.find("Bootstrapped ")? + "Bootstrapped ".len()..];
    let pct_end = rest.find('%')?;
    let percent: u8 = rest[..pct_end].trim().parse().ok().filter(|p| *p <= 100)?;
    let rest = rest[pct_end + 1..].trim_start();
    let (tag, summary) = match rest.strip_prefix('(') {
        Some(r) => {
            let close = r.find(')').unwrap_or(r.len());
            let tag = r[..close].to_string();
            let summary = r.get(close + 1..).unwrap_or("").trim_start_matches(':').trim();
            (tag, summary)
        }
        None => (String::new(), rest.trim_start_matches(':').trim()),
    };
    Some(Bootstrap { percent, tag, summary: summary.chars().take(120).collect() })
}

/// Warning / error lines worth showing when Tor fails.
pub fn log_problem(line: &str) -> Option<String> {
    let i = line.find("[warn]").or_else(|| line.find("[err]"))?;
    let msg = line[i..].split_once(']').map(|x| x.1).unwrap_or("").trim();
    (!msg.is_empty()).then(|| msg.chars().take(200).collect())
}

/* ---------------------------------------------------- control protocol */

/// Final status line of a control reply ("250 OK" -> Ok).
pub fn control_ok(reply: &str) -> Result<(), String> {
    let last = reply.lines().rev().find(|l| l.len() >= 4 && l.as_bytes()[3] == b' ').unwrap_or("");
    if last.starts_with("250 ") {
        Ok(())
    } else if last.is_empty() {
        Err("Tor: keine Antwort".into())
    } else {
        Err(format!("Tor: {}", last.chars().take(120).collect::<String>()))
    }
}

/// A control reply is complete once a "NNN " line arrived.
pub fn control_complete(buf: &str) -> bool {
    buf.split("\r\n").any(|l| l.len() >= 4 && l.as_bytes()[3] == b' ' && l.as_bytes()[..3].iter().all(u8::is_ascii_digit))
}

pub fn authenticate_cmd(cookie: &[u8]) -> String {
    let hex: String = cookie.iter().map(|b| format!("{b:02X}")).collect();
    format!("AUTHENTICATE {hex}\r\n")
}

/// COOKIEFILE of a PROTOCOLINFO reply (for an already running Tor).
pub fn protocolinfo_cookie(reply: &str) -> Option<String> {
    let line = reply.lines().find(|l| l.contains("AUTH METHODS="))?;
    let methods = line.split("METHODS=").nth(1)?.split_whitespace().next()?;
    if !methods.split(',').any(|m| m == "COOKIE" || m == "SAFECOOKIE") {
        return None;
    }
    let q = &line[line.find("COOKIEFILE=\"")? + 12..];
    let mut out = String::new();
    let mut esc = false;
    for c in q.chars() {
        match (esc, c) {
            (true, c) => {
                out.push(c);
                esc = false;
            }
            (false, '\\') => esc = true,
            (false, '"') => return Some(out),
            (false, c) => out.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn versions_and_urls() {
        assert_eq!(parse_version_json(r#"{"binary":"x","version":"16.0.4"}"#).unwrap(), "16.0.4");
        assert!(parse_version_json(r#"{"version":"../../etc"}"#).is_err());
        assert!(parse_version_json(r#"{"version":"16.0/x"}"#).is_err());
        assert!(valid_version("15.0a3"));
        let (b, a, s) = bundle_urls(DIST_BASES[0], "16.0.4");
        assert_eq!(b, "https://dist.torproject.org/torbrowser/16.0.4/tor-expert-bundle-windows-x86_64-16.0.4.tar.gz");
        assert_eq!(a, format!("{b}.asc"));
        assert_eq!(s, "https://dist.torproject.org/torbrowser/16.0.4/sha256sums-signed-build.txt");
    }

    #[test]
    fn sums() {
        let s = "edb9451774895a2ec21935da3ba8cafbebbbc3cd2d671b03a328f48b24739d7c  geckodriver-linux-x86_64-16.0.4.tar.xz\n\
                 321a3a27026edbf40d0576515ea0c133b9848e36dd0e4c0e3c318d1704ce9db9  tor-expert-bundle-windows-i686-16.0.4.tar.gz\n\
                 A604C095282582FB7A466A47C945715F0EA148CBE8BBFE71A070970C702DBBD9 *tor-expert-bundle-windows-x86_64-16.0.4.tar.gz\n";
        assert_eq!(
            sha256_for(s, &bundle_name("16.0.4")).as_deref(),
            Some("a604c095282582fb7a466a47c945715f0ea148cbe8bbfe71a070970c702dbbd9")
        );
        assert_eq!(sha256_for(s, "tor-expert-bundle-windows-x86_64-16.0.tar.gz"), None);
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn torrc_gen() {
        let d = PathBuf::from(r"C:\Users\Max Mü\AppData\Local\PopBro\tor\data");
        let c = PathBuf::from(r"C:\x#y\cookie");
        let t = torrc(&TorConfig {
            socks_port: 41000,
            control_port: 41001,
            data_dir: &d,
            cookie_file: &c,
            geoip: None,
            geoip6: None,
            owner_pid: 4242,
        });
        assert!(t.contains("SocksPort 127.0.0.1:41000 IsolateSOCKSAuth\n"));
        assert!(t.contains("ControlPort 127.0.0.1:41001\n"));
        assert!(t.contains("CookieAuthentication 1\n"));
        assert!(t.contains("ClientOnly 1\nAvoidDiskWrites 1\n"));
        assert!(t.contains(r#"DataDirectory "C:\\Users\\Max Mü\\AppData\\Local\\PopBro\\tor\\data""#));
        assert!(t.contains(r#"CookieAuthFile "C:\\x#y\\cookie""#));
        assert!(t.contains("__OwningControllerProcess 4242\n"));
        assert_eq!(torrc_quote("a\"b\nc"), r#""a\"bc""#);
    }

    #[test]
    fn bootstrap() {
        let b = parse_bootstrap("Dec 11 10:00:00.000 [notice] Bootstrapped 45% (loading_descriptors): Loading relay descriptors").unwrap();
        assert_eq!((b.percent, b.tag.as_str(), b.summary.as_str()), (45, "loading_descriptors", "Loading relay descriptors"));
        let b = parse_bootstrap("[notice] Bootstrapped 100% (done): Done").unwrap();
        assert_eq!(b.percent, 100);
        assert_eq!(parse_bootstrap("Bootstrapped 5%: Connecting").unwrap().summary, "Connecting");
        assert!(parse_bootstrap("[notice] Opening Socks listener").is_none());
        assert!(parse_bootstrap("Bootstrapped 300% (x): y").is_none());
        assert_eq!(log_problem("Dec 11 [warn] Problem bootstrapping. Stuck at 10%").as_deref(), Some("Problem bootstrapping. Stuck at 10%"));
        assert!(log_problem("[notice] fine").is_none());
    }

    #[test]
    fn control() {
        assert!(control_ok("250 OK\r\n").is_ok());
        assert!(control_ok("515 Authentication failed: Wrong length on authentication cookie.\r\n").unwrap_err().contains("515"));
        assert!(control_ok("").is_err());
        assert!(control_complete("250-PROTOCOLINFO 1\r\n250 OK\r\n"));
        assert!(!control_complete("250-PROTOCOLINFO 1\r\n"));
        assert_eq!(authenticate_cmd(&[0xab, 0x01]), "AUTHENTICATE AB01\r\n");
        let pi = "250-PROTOCOLINFO 1\r\n250-AUTH METHODS=COOKIE,SAFECOOKIE COOKIEFILE=\"C:\\\\Tor Browser\\\\Data\\\\control_auth_cookie\"\r\n250-VERSION Tor=\"0.4.8.13\"\r\n250 OK\r\n";
        assert_eq!(protocolinfo_cookie(pi).as_deref(), Some(r"C:\Tor Browser\Data\control_auth_cookie"));
        assert_eq!(protocolinfo_cookie("250-AUTH METHODS=HASHEDPASSWORD\r\n250 OK\r\n"), None);
    }
}
