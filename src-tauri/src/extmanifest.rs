//! manifest.json of a Chrome extension: validation and the bits PopBro shows
//! (name, version, icon, permissions, options page) plus Chromium-style ids.
//! Pure, unit-tested.

use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub manifest_version: u32,
    pub permissions: Vec<String>,
    pub host_permissions: Vec<String>,
    pub options_page: Option<String>,
    /// Toolbar popup page (action / browser_action / page_action default_popup).
    pub popup: Option<String>,
    /// Relative path of the largest declared icon.
    pub icon: Option<String>,
    pub default_locale: Option<String>,
    pub key: Option<String>,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

fn is_host_pattern(p: &str) -> bool {
    p == "<all_urls>" || p.contains("://")
}

fn largest_icon(v: Option<&Value>) -> Option<String> {
    let o = v?.as_object()?;
    o.iter()
        .filter_map(|(k, v)| Some((k.parse::<u32>().ok()?, v.as_str()?)))
        .max_by_key(|(k, _)| *k)
        .map(|(_, p)| p.trim_start_matches('/').to_string())
}

pub fn parse_manifest(json: &str) -> Result<ManifestInfo, String> {
    let v: Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|_| "manifest_invalid".to_string())?;
    let o = v.as_object().ok_or("manifest_invalid")?;
    let mv = o.get("manifest_version").and_then(Value::as_u64).ok_or("manifest_version")? as u32;
    if !(2..=3).contains(&mv) {
        return Err("manifest_version".into());
    }
    let name = o.get("name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).ok_or("manifest_name")?;
    let version = o.get("version").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).ok_or("manifest_name")?;

    let mut permissions = Vec::new();
    let mut host_permissions = strings(o.get("host_permissions"));
    for p in strings(o.get("permissions")) {
        if is_host_pattern(&p) {
            host_permissions.push(p); // MV2 mixes hosts into permissions
        } else {
            permissions.push(p);
        }
    }
    // content scripts run on their match patterns: that is page access too
    if let Some(a) = o.get("content_scripts").and_then(Value::as_array) {
        for cs in a {
            for m in strings(cs.get("matches")) {
                if !host_permissions.contains(&m) {
                    host_permissions.push(m);
                }
            }
        }
    }
    let options_page = o
        .get("options_ui")
        .and_then(|u| u.get("page"))
        .and_then(Value::as_str)
        .or_else(|| o.get("options_page").and_then(Value::as_str))
        .map(|s| s.trim_start_matches('/').to_string())
        .filter(|s| !s.is_empty() && !s.contains(".."));
    let popup = ["action", "browser_action", "page_action"]
        .iter()
        .find_map(|k| o.get(*k).and_then(|a| a.get("default_popup")).and_then(Value::as_str))
        .map(|s| s.trim_start_matches('/').to_string())
        .filter(|s| !s.is_empty() && !s.contains(".."));
    let icon = largest_icon(o.get("icons"))
        .or_else(|| largest_icon(o.get("action").and_then(|a| a.get("default_icon"))))
        .or_else(|| largest_icon(o.get("browser_action").and_then(|a| a.get("default_icon"))))
        .filter(|s| !s.contains(".."));
    Ok(ManifestInfo {
        name: name.to_string(),
        version: version.to_string(),
        description: o.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
        manifest_version: mv,
        permissions,
        host_permissions,
        options_page,
        popup,
        icon,
        default_locale: o.get("default_locale").and_then(Value::as_str).map(str::to_string),
        key: o.get("key").and_then(Value::as_str).map(str::to_string),
    })
}

/// `__MSG_key__` -> text of `_locales/<lang>/messages.json` (given as JSON); other text unchanged.
pub fn resolve_msg(text: &str, messages_json: Option<&str>) -> String {
    let Some(key) = text.strip_prefix("__MSG_").and_then(|t| t.strip_suffix("__")) else {
        return text.to_string();
    };
    let found = messages_json
        .and_then(|j| serde_json::from_str::<Value>(j.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| {
            let obj = v.as_object()?;
            // message keys are case-insensitive
            let m = obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?.1;
            m.get("message")?.as_str().map(str::to_string)
        });
    found.unwrap_or_else(|| text.to_string())
}

/// Chromium maps the first 128 bits of a SHA-256 to 32 letters a-p.
fn id_from_hash(digest: &[u8]) -> String {
    digest[..16]
        .iter()
        .flat_map(|b| [b >> 4, b & 0xf])
        .map(|n| (b'a' + n) as char)
        .collect()
}

/// Extension id from the manifest `key` (base64 DER public key); fixed across machines.
pub fn id_from_key(key_b64: &str) -> Option<String> {
    let der = base64::engine::general_purpose::STANDARD.decode(key_b64.trim()).ok()?;
    (!der.is_empty()).then(|| id_from_hash(&Sha256::digest(&der)))
}

/// Stable local id for extensions without a key (derived from the name).
pub fn id_from_name(name: &str) -> String {
    id_from_hash(&Sha256::digest(name.trim().to_lowercase().as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mv3_basic() {
        let m = parse_manifest(
            r#"{"manifest_version":3,"name":"Dark Reader","version":"4.9.80","description":"Dark mode",
                "permissions":["storage","tabs"],"host_permissions":["<all_urls>"],
                "icons":{"16":"i16.png","128":"/icons/i128.png","48":"i48.png"},
                "options_ui":{"page":"options.html"}}"#,
        )
        .unwrap();
        assert_eq!(m.manifest_version, 3);
        assert_eq!(m.permissions, ["storage", "tabs"]);
        assert_eq!(m.host_permissions, ["<all_urls>"]);
        assert_eq!(m.icon.as_deref(), Some("icons/i128.png"));
        assert_eq!(m.options_page.as_deref(), Some("options.html"));
    }

    #[test]
    fn mv2_hosts_split_and_content_scripts() {
        let m = parse_manifest(
            "\u{feff}{\"manifest_version\":2,\"name\":\"X\",\"version\":\"1\",\"options_page\":\"o.html\",
             \"permissions\":[\"cookies\",\"https://*.example.com/*\"],
             \"content_scripts\":[{\"matches\":[\"http://a.test/*\"],\"js\":[\"c.js\"]}],
             \"browser_action\":{\"default_icon\":{\"19\":\"a.png\",\"38\":\"b.png\"}}}",
        )
        .unwrap();
        assert_eq!(m.manifest_version, 2);
        assert_eq!(m.permissions, ["cookies"]);
        assert_eq!(m.host_permissions, ["https://*.example.com/*", "http://a.test/*"]);
        assert_eq!(m.icon.as_deref(), Some("b.png"));
        assert_eq!(m.options_page.as_deref(), Some("o.html"));
    }

    #[test]
    fn rejects_invalid() {
        assert_eq!(parse_manifest("nope").unwrap_err(), "manifest_invalid");
        assert_eq!(parse_manifest("[]").unwrap_err(), "manifest_invalid");
        assert_eq!(parse_manifest(r#"{"name":"a","version":"1"}"#).unwrap_err(), "manifest_version");
        assert_eq!(parse_manifest(r#"{"manifest_version":1,"name":"a","version":"1"}"#).unwrap_err(), "manifest_version");
        assert_eq!(parse_manifest(r#"{"manifest_version":3,"version":"1"}"#).unwrap_err(), "manifest_name");
        assert_eq!(parse_manifest(r#"{"manifest_version":3,"name":" ","version":"1"}"#).unwrap_err(), "manifest_name");
        // path escape in options page is dropped
        let m = parse_manifest(r#"{"manifest_version":3,"name":"a","version":"1","options_page":"../x.html"}"#).unwrap();
        assert_eq!(m.options_page, None);
    }

    #[test]
    fn messages() {
        let j = r#"{"extName":{"message":"Bitwarden Passwort-Manager"}}"#;
        assert_eq!(resolve_msg("__MSG_extName__", Some(j)), "Bitwarden Passwort-Manager");
        assert_eq!(resolve_msg("__MSG_extname__", Some(j)), "Bitwarden Passwort-Manager");
        assert_eq!(resolve_msg("__MSG_other__", Some(j)), "__MSG_other__");
        assert_eq!(resolve_msg("__MSG_extName__", None), "__MSG_extName__");
        assert_eq!(resolve_msg("Plain", Some(j)), "Plain");
    }

    #[test]
    fn ids() {
        // SHA-256("") = e3b0c442 98fc1c14 9afbf4c8 996fb924: every hex digit maps to a letter a-p
        let expected: String = "e3b0c44298fc1c149afbf4c8996fb924"
            .chars()
            .map(|c| (b'a' + c.to_digit(16).unwrap() as u8) as char)
            .collect();
        assert_eq!(id_from_hash(&Sha256::digest(b"")), expected);
        let a = id_from_key("TUlJQkl6QU5CZ2txaGtpRzl3MEJBUUVGQUFPQ0FROEFNSUlCQ2dLQ0FRRUF2dw==").unwrap();
        assert_eq!(a.len(), 32);
        assert!(a.bytes().all(|b| (b'a'..=b'p').contains(&b)));
        assert_ne!(Some(a), id_from_key("AAAA"));
        assert_eq!(id_from_key("%%%"), None);
        assert_eq!(id_from_name(" Dark Reader "), id_from_name("dark reader"));
        assert_eq!(id_from_name("x").len(), 32);
    }
}
