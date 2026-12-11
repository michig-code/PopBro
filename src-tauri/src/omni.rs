//! Address-bar suggestions from the web (DuckDuckGo autocomplete).
//!
//! History and bookmarks are read by the UI through the existing encrypted
//! store commands (`history_list`, `bookmarks_list`); only the internet part
//! lives here. Only the normal window may ask: private windows must never
//! send what they type from outside their own proxy, so they get nothing.

use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Webview};

use crate::vault;

const AC_URL: &str = "https://duckduckgo.com/ac/";
const MAX_QUERY_CHARS: usize = 200;
const MAX_RESULTS: usize = 8;

fn client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_millis(1500))
                .redirect(reqwest::redirect::Policy::none())
                .user_agent("PopBro")
                .build()
                .map_err(|_| "client".to_string())
        })
        .as_ref()
        .map_err(|e| e.clone())
}

/// Pull the suggestion strings out of the `type=list` answer:
/// `["query", ["suggestion", ...]]`.
fn parse_list(v: &Value) -> Vec<String> {
    v.get(1)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().chars().take(MAX_QUERY_CHARS).collect::<String>())
                .filter(|s| !s.is_empty())
                .take(MAX_RESULTS)
                .collect()
        })
        .unwrap_or_default()
}

/// Search suggestions for the typed text. Errors and timeouts give an empty
/// list: suggestions are a nicety, never a failure.
#[tauri::command]
pub async fn omni_suggest(app: AppHandle, webview: Webview, q: String) -> Result<Vec<String>, String> {
    if webview.label() != "ui" || vault::require_unlocked(&app).is_err() {
        return Ok(Vec::new());
    }
    let q: String = q.trim().chars().take(MAX_QUERY_CHARS).collect();
    if q.is_empty() || q.contains("://") {
        return Ok(Vec::new());
    }
    let Ok(c) = client() else { return Ok(Vec::new()) };
    let resp = match c.get(AC_URL).query(&[("q", q.as_str()), ("type", "list")]).send().await {
        Ok(r) if r.status().is_success() => r,
        _ => return Ok(Vec::new()),
    };
    Ok(resp.json::<Value>().await.map(|v| parse_list(&v)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_list_answer() {
        let v: Value = serde_json::from_str(r#"["goo",["google","google maps"," "]]"#).unwrap();
        assert_eq!(parse_list(&v), vec!["google".to_string(), "google maps".to_string()]);
        assert!(parse_list(&Value::Null).is_empty());
    }
}
