//! AI website logins (Windows: embedded login panels) are not available on
//! Android yet; only API keys are supported there.

pub fn is_service(_mode: &str) -> bool {
    false
}
