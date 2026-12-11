//! Chrome extension packages: CRX2/CRX3 container parsing, safe unzip and
//! Chrome Web Store id/URL handling. Pure (no Tauri), unit-tested.
//!
//! CRX3: "Cr24" | u32le 3 | u32le header_len | header (protobuf, signatures) | ZIP
//! CRX2: "Cr24" | u32le 2 | u32le key_len | u32le sig_len | key | sig | ZIP
//! We do not verify the signatures: the user installs deliberately and the
//! files are unpacked as an unpacked extension (id derived by WebView2).

use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 20_000;
const MAX_TOTAL: u64 = 400 * 1024 * 1024;

/// Slice of the ZIP payload inside a CRX (or the data itself if it already is a ZIP).
pub fn zip_payload(data: &[u8]) -> Result<&[u8], String> {
    if data.starts_with(b"PK\x03\x04") {
        return Ok(data);
    }
    if data.len() < 12 || &data[..4] != b"Cr24" {
        return Err("not_crx".into());
    }
    let u32at = |o: usize| u32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as usize;
    let start = match u32at(4) {
        3 => 12usize.checked_add(u32at(8)),
        2 => {
            if data.len() < 16 {
                return Err("crx_truncated".into());
            }
            16usize.checked_add(u32at(8)).and_then(|v| v.checked_add(u32at(12)))
        }
        _ => return Err("crx_version".into()),
    }
    .ok_or("crx_truncated")?;
    if start >= data.len() {
        return Err("crx_truncated".into());
    }
    let zip = &data[start..];
    if !zip.starts_with(b"PK") {
        return Err("crx_no_zip".into());
    }
    Ok(zip)
}

/// Unzip `zip` into the (new) directory `dest`. Rejects path traversal, caps
/// entry count and total size, skips Chrome's reserved `_metadata` folder.
pub fn unzip_to(zip: &[u8], dest: &Path) -> Result<(), String> {
    let mut ar = zip::ZipArchive::new(Cursor::new(zip)).map_err(|_| "bad_zip".to_string())?;
    if ar.len() > MAX_ENTRIES {
        return Err("zip_too_big".into());
    }
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut total = 0u64;
    for i in 0..ar.len() {
        let mut f = ar.by_index(i).map_err(|_| "bad_zip".to_string())?;
        let rel: PathBuf = f.enclosed_name().ok_or("zip_unsafe_path")?;
        if rel.components().next().is_some_and(|c| c.as_os_str() == "_metadata") {
            continue;
        }
        let out = dest.join(&rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut file = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        // Never trust the declared size: cap what is really read.
        let mut limited = (&mut f).take(MAX_TOTAL - total + 1);
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = limited.read(&mut buf).map_err(|_| "bad_zip".to_string())?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > MAX_TOTAL {
                return Err("zip_too_big".into());
            }
            file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// A Web Store id: 32 characters a-p.
pub fn is_store_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Accepts a bare id or any Web Store URL
/// (chromewebstore.google.com/detail/<name>/<id>, chrome.google.com/webstore/detail/<name>/<id>).
pub fn parse_store_id(input: &str) -> Result<String, String> {
    let s = input.trim();
    if is_store_id(s) {
        return Ok(s.to_string());
    }
    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")).ok_or("store_input")?;
    let (host, path) = rest.split_once('/').ok_or("store_input")?;
    let host = host.to_ascii_lowercase();
    if host != "chromewebstore.google.com" && host != "chrome.google.com" {
        return Err("store_host".into());
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    path.split('/')
        .find(|seg| is_store_id(seg))
        .map(str::to_string)
        .ok_or_else(|| "store_input".to_string())
}

/// Path prefix the Web Store button navigates to; the tab's on_navigation
/// cancels it and asks the UI to stage the install (user still confirms).
pub const STORE_INSTALL_PATH: &str = "/__popbro_install__/";

/// The id from a store-button navigation (`https://chromewebstore.google.com/__popbro_install__/<id>`).
pub fn store_button_id(host: Option<&str>, path: &str) -> Option<String> {
    if host != Some("chromewebstore.google.com") {
        return None;
    }
    let id = path.strip_prefix(STORE_INSTALL_PATH)?;
    is_store_id(id).then(|| id.to_string())
}

/// Init script for normal tabs: on Chrome Web Store detail pages, adds an
/// "Add to PopBro" button (the store's own button only works in Chrome).
pub const STORE_BUTTON_JS: &str = r#"(()=>{if(location.hostname!=='chromewebstore.google.com'||window.top!==window)return;
const de=(navigator.language||'').toLowerCase().startsWith('de');
const label=de?'Zu PopBro hinzufügen':'Add to PopBro';
function idOf(){const m=location.pathname.match(/\/detail\/(?:[^/]+\/)?([a-p]{32})(?:[/?#]|$)/);return m&&m[1];}
function sync(){let b=document.getElementById('__popbro_add');const id=idOf();
if(!id){if(b)b.remove();return;}
if(!b){b=document.createElement('button');b.id='__popbro_add';b.type='button';b.textContent='＋ '+label;
b.style.cssText='position:fixed;right:24px;bottom:24px;z-index:2147483647;padding:12px 20px;border:0;border-radius:999px;font:600 15px system-ui,sans-serif;color:#fff;background:linear-gradient(135deg,#2bb5b5,#8a5cf6 60%,#f08a4b);box-shadow:0 8px 24px rgba(0,0,0,.3);cursor:pointer';
b.addEventListener('click',()=>{const i=idOf();if(i)location.href='https://chromewebstore.google.com/__popbro_install__/'+i;});
(document.body||document.documentElement).appendChild(b);}}
setInterval(sync,800);document.addEventListener('DOMContentLoaded',sync);})();"#;

pub fn store_download_url(id: &str) -> String {
    format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion=143.0.0.0&acceptformat=crx2,crx3&x=id%3D{id}%26installsource%3Dondemand%26uc"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (n, d) in files {
            w.start_file(*n, opts).unwrap();
            w.write_all(d).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn crx3(zip: &[u8], header: &[u8]) -> Vec<u8> {
        let mut v = b"Cr24".to_vec();
        v.extend(3u32.to_le_bytes());
        v.extend((header.len() as u32).to_le_bytes());
        v.extend(header);
        v.extend(zip);
        v
    }

    #[test]
    fn crx3_payload() {
        let z = make_zip(&[("manifest.json", b"{}")]);
        let c = crx3(&z, &[1, 2, 3, 4, 5]);
        assert_eq!(zip_payload(&c).unwrap(), &z[..]);
    }

    #[test]
    fn crx2_payload() {
        let z = make_zip(&[("a", b"b")]);
        let mut c = b"Cr24".to_vec();
        c.extend(2u32.to_le_bytes());
        c.extend(3u32.to_le_bytes());
        c.extend(2u32.to_le_bytes());
        c.extend([9, 9, 9, 8, 8]);
        c.extend(&z);
        assert_eq!(zip_payload(&c).unwrap(), &z[..]);
    }

    #[test]
    fn plain_zip_and_garbage() {
        let z = make_zip(&[("a", b"b")]);
        assert_eq!(zip_payload(&z).unwrap(), &z[..]);
        assert_eq!(zip_payload(b"hello world, not a crx").unwrap_err(), "not_crx");
        assert!(zip_payload(b"Cr24").is_err());
        let mut bad = b"Cr24".to_vec();
        bad.extend(9u32.to_le_bytes());
        bad.extend(0u32.to_le_bytes());
        assert_eq!(zip_payload(&bad).unwrap_err(), "crx_version");
        // header length pointing past the end
        let mut big = b"Cr24".to_vec();
        big.extend(3u32.to_le_bytes());
        big.extend(u32::MAX.to_le_bytes());
        big.extend([0; 8]);
        assert!(zip_payload(&big).is_err());
        // header ok but no zip behind it
        assert_eq!(zip_payload(&crx3(b"XXXXXXXX", &[0; 4])).unwrap_err(), "crx_no_zip");
    }

    #[test]
    fn unzip_roundtrip_and_skips_metadata() {
        let z = make_zip(&[
            ("manifest.json", b"{\"a\":1}"),
            ("js/bg.js", b"x"),
            ("_metadata/verified_contents.json", b"{}"),
        ]);
        let dir = std::env::temp_dir().join(format!("crxtest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        unzip_to(&z, &dir).unwrap();
        assert_eq!(std::fs::read(dir.join("manifest.json")).unwrap(), b"{\"a\":1}");
        assert!(dir.join("js/bg.js").is_file());
        assert!(!dir.join("_metadata").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unzip_rejects_traversal() {
        let z = make_zip(&[("../evil.txt", b"x")]);
        let dir = std::env::temp_dir().join(format!("crxtest-t-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(unzip_to(&z, &dir).unwrap_err(), "zip_unsafe_path");
        assert!(!dir.parent().unwrap().join("evil.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn store_ids() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        assert!(is_store_id(id));
        assert!(!is_store_id("ddkjiahejlhfcafbddmgiahcphecmpf"));
        assert!(!is_store_id("ddkjiahejlhfcafbddmgiahcphecmpfz"));
        assert_eq!(parse_store_id(&format!("  {id} ")).unwrap(), id);
        assert_eq!(
            parse_store_id(&format!("https://chromewebstore.google.com/detail/ublock-origin-lite/{id}?hl=de")).unwrap(),
            id
        );
        assert_eq!(parse_store_id(&format!("https://chrome.google.com/webstore/detail/{id}")).unwrap(), id);
        assert_eq!(parse_store_id(&format!("https://evil.example/detail/x/{id}")).unwrap_err(), "store_host");
        assert_eq!(parse_store_id("https://chromewebstore.google.com/category/extensions").unwrap_err(), "store_input");
        assert_eq!(parse_store_id("blah").unwrap_err(), "store_input");
        assert!(store_download_url(id).contains(&format!("x=id%3D{id}%26")));
    }
}
