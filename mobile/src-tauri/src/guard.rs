//! JSON views of the shared tracker / script-guard rules, used by the JNI
//! bridge (Kotlin, per request) and by typed-URL navigation (Rust).

use std::sync::OnceLock;

use serde_json::{json, Value};

use crate::blocker_rules::Rules;
use crate::scriptguard_rules as sg;

fn rules() -> &'static Rules {
    static R: OnceLock<Rules> = OnceLock::new();
    R.get_or_init(Rules::builtin)
}

/// Third-party request to a listed tracker host?
pub fn block_request(url: &str, page_url: &str) -> bool {
    rules().should_block(page_url, url).is_some()
}

/// {score, warn, host, reasons:[{code, detail, score}]}
pub fn check_url(url: &str) -> Value {
    let reasons = sg::check_url(url);
    let score = sg::url_score(&reasons);
    json!({
        "score": score,
        "warn": score >= sg::URL_WARN_SCORE,
        "host": sg::host_of(url),
        "reasons": reasons.iter().map(|r| json!({"code": r.code, "detail": r.detail, "score": r.score})).collect::<Vec<_>>(),
    })
}

/// {level, score, category, findings:[{category, rule, score}]}
pub fn scan_script(src: &str, script_url: &str, page_url: &str) -> Value {
    let v = sg::scan_script(src, script_url, page_url);
    let level = match v.level {
        sg::Level::Clean => "clean",
        sg::Level::Suspicious => "suspicious",
        sg::Level::Malicious => "malicious",
    };
    json!({
        "level": level,
        "score": v.score,
        "category": v.category.map(|c| c.code()),
        "findings": v.findings.iter().map(|f| json!({"category": f.category.code(), "rule": f.rule, "score": f.score})).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_is_blocked_third_party_only() {
        assert!(block_request("https://www.google-analytics.com/analytics.js", "https://example.org/"));
        assert!(!block_request("https://example.org/app.js", "https://example.org/"));
    }

    #[test]
    fn json_shapes() {
        let v = check_url("https://example.org/");
        assert_eq!(v["warn"], false);
        let s = scan_script("console.log(1)", "https://a.example/x.js", "https://a.example/");
        assert_eq!(s["level"], "clean");
    }
}
