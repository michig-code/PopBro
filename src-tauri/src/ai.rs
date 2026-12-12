//! AI features: provider config, API keys (only inside the encrypted vault
//! store, never returned to the UI), streaming chat and page-text capture.
//!
//! All HTTP happens here in Rust (no CORS, keys never reach any webview).
//! Tab webviews have no IPC capability; only the "ui" webview can call these
//! commands. Results stream to it via the events
//!   "ai-delta" {request_id, text}   and   "ai-done" {request_id, error?, cancelled?}
//!
//! Stored in the vault settings: "ai.config" (provider, models, base URLs,
//! include_page) and "ai.key.<provider>" (the secret).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, EventTarget, Manager};

use crate::ai_stream::{
    build_request, build_system_prompt, delta_for, http_error_text, normalize_turns,
    valid_base_url, ChatTurn, Delta, Kind, LineParser, PageText, SseParser,
};
use crate::vault;

const PROVIDERS: [&str; 5] = ["anthropic", "openai", "gemini", "ollama", "compatible"];
const CONFIG_KEY: &str = "ai.config";
const IDLE_TIMEOUT: Duration = Duration::from_secs(90);

fn default_model(p: &str) -> &'static str {
    match p {
        "anthropic" => "claude-sonnet-5-5",
        "openai" => "gpt-5",
        "gemini" => "gemini-3.5-flash-lite",
        "ollama" => "llama3.2",
        _ => "",
    }
}

fn default_base_url(p: &str) -> &'static str {
    match p {
        "ollama" => "http://localhost:11434",
        "compatible" => "https://openrouter.ai/api/v1",
        _ => "",
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct AiConfig {
    provider: String,
    models: HashMap<String, String>,
    base_urls: HashMap<String, String>,
    include_page: bool,
    /// "api" or a web service id (see aiweb.rs) shown when the sidebar opens.
    default_mode: String,
}

impl Default for AiConfig {
    fn default() -> Self {
        AiConfig {
            provider: "anthropic".into(),
            models: HashMap::new(),
            base_urls: HashMap::new(),
            include_page: true,
            default_mode: "api".into(),
        }
    }
}

impl AiConfig {
    fn model(&self, p: &str) -> String {
        self.models
            .get(p)
            // "gemini-2.5-flash" was the old default: move it to the new one.
            .filter(|m| !m.trim().is_empty() && m.as_str() != "gemini-2.5-flash")
            .cloned()
            .unwrap_or_else(|| default_model(p).to_string())
    }
    fn base_url(&self, p: &str) -> String {
        self.base_urls
            .get(p)
            .filter(|m| !m.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| default_base_url(p).to_string())
    }
}

fn load_config(app: &AppHandle) -> AiConfig {
    vault::setting_json(app, CONFIG_KEY)
        .and_then(|v| serde_json::from_value(v).ok())
        .filter(|c: &AiConfig| PROVIDERS.contains(&c.provider.as_str()))
        .unwrap_or_default()
}

fn save_config(app: &AppHandle, c: &AiConfig) -> Result<(), String> {
    vault::set_setting_json(app, CONFIG_KEY, serde_json::to_value(c).map_err(|e| e.to_string())?)
}

fn key_name(provider: &str) -> String {
    format!("ai.key.{provider}")
}

fn load_key(app: &AppHandle, provider: &str) -> Option<String> {
    vault::setting_json(app, &key_name(provider))
        .and_then(|v| v.as_str().map(String::from))
        .filter(|k| !k.is_empty())
}

fn check_provider(p: &str) -> Result<(), String> {
    PROVIDERS.contains(&p).then_some(()).ok_or_else(|| "Unbekannter Anbieter".to_string())
}

/// Last 4 chars, but only for keys long enough that this reveals little.
fn last4(key: &str) -> String {
    let n = key.chars().count();
    if n < 12 {
        return String::new();
    }
    key.chars().skip(n - 4).collect()
}

/* ------------------------------------------------------------ commands */

#[tauri::command]
pub async fn ai_get_config(app: AppHandle) -> Result<Value, String> {
    vault::require_unlocked(&app)?;
    let c = load_config(&app);
    let mut models = serde_json::Map::new();
    let mut base_urls = serde_json::Map::new();
    let mut keys = serde_json::Map::new();
    let mut defaults = serde_json::Map::new();
    for p in PROVIDERS {
        models.insert(p.into(), json!(c.model(p)));
        base_urls.insert(p.into(), json!(c.base_url(p)));
        defaults.insert(p.into(), json!({"model": default_model(p), "base_url": default_base_url(p)}));
        let k = load_key(&app, p);
        keys.insert(
            p.into(),
            json!({"set": k.is_some(), "last4": k.as_deref().map(last4).unwrap_or_default()}),
        );
    }
    Ok(json!({
        "provider": c.provider,
        "models": models,
        "base_url": c.base_url(&c.provider),
        "base_urls": base_urls,
        "include_page": c.include_page,
        "default_mode": c.default_mode,
        "keys": keys,
        "defaults": defaults,
        "model_suggestions": {"anthropic": ["claude-sonnet-5-5", "claude-opus-5-5", "claude-haiku-5-5"]},
    }))
}

/// Partial update: any of provider, models{p:m}, base_urls{p:u}, base_url
/// (for `provider`/the current one), include_page.
#[tauri::command]
pub async fn ai_set_config(app: AppHandle, patch: Value) -> Result<(), String> {
    vault::require_unlocked(&app)?;
    let mut c = load_config(&app);
    if let Some(p) = patch["provider"].as_str() {
        check_provider(p)?;
        c.provider = p.to_string();
    }
    if let Some(m) = patch["models"].as_object() {
        for (p, v) in m {
            check_provider(p)?;
            let v = v.as_str().unwrap_or("").trim();
            if v.chars().count() > 100 {
                return Err("Modellname zu lang".into());
            }
            c.models.insert(p.clone(), v.to_string());
        }
    }
    let mut set_url = |p: &str, u: &str| -> Result<(), String> {
        check_provider(p)?;
        let u = u.trim().trim_end_matches('/');
        if !u.is_empty() && !valid_base_url(u) {
            return Err("Ungültige Basis-URL (http:// oder https://)".into());
        }
        c.base_urls.insert(p.to_string(), u.to_string());
        Ok(())
    };
    if let Some(m) = patch["base_urls"].as_object() {
        for (p, u) in m {
            set_url(p, u.as_str().unwrap_or(""))?;
        }
    }
    if let Some(u) = patch["base_url"].as_str() {
        let p = patch["provider"].as_str().unwrap_or(&c.provider.clone()).to_string();
        set_url(&p, u)?;
    }
    if let Some(b) = patch["include_page"].as_bool() {
        c.include_page = b;
    }
    if let Some(m) = patch["default_mode"].as_str() {
        if m != "api" && !crate::aiweb::is_service(m) {
            return Err("Unbekannter Modus".into());
        }
        c.default_mode = m.to_string();
    }
    save_config(&app, &c)
}

#[tauri::command]
pub async fn ai_set_key(app: AppHandle, provider: String, key: String) -> Result<(), String> {
    vault::require_unlocked(&app)?;
    check_provider(&provider)?;
    let key = key.trim();
    if key.is_empty() || key.chars().count() > 500 || key.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Ungültiger API-Schlüssel".into());
    }
    vault::set_setting_json(&app, &key_name(&provider), Value::String(key.to_string()))
}

#[tauri::command]
pub async fn ai_clear_key(app: AppHandle, provider: String) -> Result<(), String> {
    vault::require_unlocked(&app)?;
    check_provider(&provider)?;
    vault::set_setting_json(&app, &key_name(&provider), Value::Null)
}

#[derive(Default)]
pub struct AiState {
    jobs: Mutex<HashMap<String, JoinHandle<()>>>,
    client: Mutex<Option<reqwest::Client>>,
}

impl AiState {
    fn client(&self) -> Result<reqwest::Client, String> {
        let mut g = self.client.lock().unwrap();
        if let Some(c) = g.as_ref() {
            return Ok(c.clone());
        }
        let c = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            // never follow redirects: they could carry our key header elsewhere
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("PopBro")
            .build()
            .map_err(|e| e.to_string())?;
        *g = Some(c.clone());
        Ok(c)
    }
}

fn emit_ui<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    let _ = app.emit_to(EventTarget::webview("ui"), event, payload);
}

#[derive(Deserialize)]
pub struct ChatMsg {
    role: String,
    content: String,
}

#[tauri::command]
pub async fn ai_chat(
    app: AppHandle,
    request_id: String,
    messages: Vec<ChatMsg>,
    include_page: bool,
    tab_id: Option<u32>,
) -> Result<Value, String> {
    vault::require_unlocked(&app)?;
    if request_id.is_empty()
        || request_id.len() > 64
        || !request_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Ungültige Anfrage-ID".into());
    }
    let cfg = load_config(&app);
    let provider = cfg.provider.clone();
    let key = load_key(&app, &provider);
    let turns: Vec<ChatTurn> = messages
        .into_iter()
        .map(|m| ChatTurn { role: m.role, content: m.content })
        .collect();
    let turns = normalize_turns(&turns)?;

    let page = match (include_page, tab_id) {
        (true, Some(id)) => fetch_page_text(&app, id).await,
        _ => None,
    };
    let page_meta = page.as_ref().map(|p| {
        json!({"title": p.title, "url": p.url, "chars": p.text.chars().count(), "truncated": p.truncated})
    });
    let system = build_system_prompt(page.as_ref());
    let prepared = build_request(
        &provider,
        &cfg.model(&provider),
        &cfg.base_url(&provider),
        key.as_deref(),
        &system,
        &turns,
    )?;
    let client = app.state::<AiState>().client()?;

    let task_app = app.clone();
    let rid = request_id.clone();
    let handle = tauri::async_runtime::spawn(async move {
        let result = stream_chat(&task_app, &client, &rid, prepared).await;
        emit_ui(&task_app, "ai-done", json!({"request_id": rid, "error": result.err()}));
        task_app.state::<AiState>().jobs.lock().unwrap().remove(&rid);
    });
    if let Some(old) = app.state::<AiState>().jobs.lock().unwrap().insert(request_id, handle) {
        old.abort();
    }
    Ok(json!({ "page": page_meta }))
}

#[tauri::command]
pub fn ai_cancel(app: AppHandle, request_id: String) {
    let job = app.state::<AiState>().jobs.lock().unwrap().remove(&request_id);
    if let Some(h) = job {
        h.abort();
        emit_ui(&app, "ai-done", json!({"request_id": request_id, "cancelled": true}));
    }
}

async fn stream_chat(
    app: &AppHandle,
    client: &reqwest::Client,
    rid: &str,
    prep: crate::ai_stream::Prepared,
) -> Result<(), String> {
    let mut req = client.post(&prep.url).json(&prep.body);
    for (k, v) in &prep.headers {
        req = req.header(*k, v);
    }
    let resp = req.send().await.map_err(|e| {
        if e.is_connect() {
            "Keine Verbindung zum Anbieter".to_string()
        } else {
            // reqwest errors can embed the URL (no secrets: keys are in headers)
            format!("Netzwerkfehler: {}", e.without_url())
        }
    })?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(http_error_text(status.as_u16(), &body));
    }

    let mut stream = resp.bytes_stream();
    let mut sse = SseParser::new();
    let mut lines = LineParser::new();
    let ndjson = prep.kind == Kind::Ollama;
    let mut finished = false;

    // Returns Ok(true) when the provider signalled completion.
    let handle = |delta: Delta| -> Result<bool, String> {
        match delta {
            Delta::Text(t) => {
                emit_ui(app, "ai-delta", json!({"request_id": rid, "text": t}));
                Ok(false)
            }
            Delta::Done => Ok(true),
            Delta::Error(e) => Err(e),
            Delta::None => Ok(false),
        }
    };

    while !finished {
        let chunk = match tokio::time::timeout(IDLE_TIMEOUT, stream.next()).await {
            Err(_) => return Err("Zeitüberschreitung: keine Antwort vom Anbieter".into()),
            Ok(None) => break,
            Ok(Some(Err(e))) => return Err(format!("Verbindung unterbrochen: {}", e.without_url())),
            Ok(Some(Ok(c))) => c,
        };
        if ndjson {
            for l in lines.feed(&chunk) {
                finished |= handle(delta_for(prep.kind, None, &l))?;
            }
        } else {
            for ev in sse.feed(&chunk) {
                finished |= handle(delta_for(prep.kind, ev.event.as_deref(), &ev.data))?;
            }
        }
    }
    // flush an unterminated last event/line
    if ndjson {
        if let Some(l) = lines.finish() {
            handle(delta_for(prep.kind, None, &l))?;
        }
    } else if let Some(ev) = sse.finish() {
        handle(delta_for(prep.kind, ev.event.as_deref(), &ev.data))?;
    }
    Ok(())
}

/* ------------------------------------------------------- page capture */

#[cfg(windows)]
pub(crate) async fn fetch_page_text(app: &AppHandle, tab_id: u32) -> Option<PageText> {
    use webview2_com::ExecuteScriptCompletedHandler;
    use windows::core::HSTRING;

    let wv = app.get_webview(&format!("tab-{tab_id}"))?;
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    wv.with_webview(move |w| {
        // runs on the UI thread; the callback fires there as well
        let run = || -> windows::core::Result<()> {
            unsafe {
                let core = w.controller().CoreWebView2()?;
                let handler = ExecuteScriptCompletedHandler::create(Box::new(move |res, json| {
                    if res.is_ok() {
                        let _ = tx.send(json);
                    }
                    Ok(())
                }));
                core.ExecuteScript(&HSTRING::from(crate::ai_stream::PAGE_SCRIPT), &handler)
            }
        };
        if let Err(e) = run() {
            crate::diag::log(format!("ai: page script failed: {e}"));
        }
    })
    .ok()?;
    let raw = tokio::time::timeout(Duration::from_secs(3), rx).await.ok()?.ok()?;
    crate::ai_stream::parse_page_result(&raw)
}

/// Android build (mobile/src-tauri): the tab is a native WebView behind the
/// popbro-tabs plugin.
#[cfg(target_os = "android")]
pub(crate) async fn fetch_page_text(app: &AppHandle, tab_id: u32) -> Option<PageText> {
    crate::tabs::page_text(app, tab_id).await
}

#[cfg(not(any(windows, target_os = "android")))]
pub(crate) async fn fetch_page_text(_app: &AppHandle, _tab_id: u32) -> Option<PageText> {
    None
}
