//! AI web panels: the official AI websites embedded in the AI sidebar.
//!
//! The user signs in on the real site (claude.ai, chatgpt.com, ...) exactly
//! like in a normal tab. PopBro never reads session tokens and never calls
//! private endpoints. The panels are child webviews `aiweb-<service>` that
//! * carry no capability (see capabilities/default.json: only "ui" has IPC),
//! * share the encrypted tab profile (same data dir and the same
//!   `TAB_BROWSER_ARGS`, otherwise WebView2 refuses the shared environment),
//!   so a login made here also works in normal tabs and vice versa,
//! * may only navigate inside the service and its sign-in providers; every
//!   other link opens as a normal PopBro tab ("tab-open-request"),
//! * are created lazily and kept alive (hidden) when switching.
//!
//! OAuth popups (window.open to Google/Apple/Microsoft sign-in) use
//! `NewWindowResponse::Allow`: WebView2 itself creates the popup in the same
//! environment, so `window.opener` keeps working. Popups to any other host
//! are turned into a normal tab.

use std::sync::Mutex;

use serde::Serialize;
use tauri::webview::{NewWindowResponse, WebviewBuilder};
use tauri::{AppHandle, Emitter, EventTarget, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl};

use crate::vault;

struct Service {
    id: &'static str,
    url: &'static str,
    /// Host suffixes of the service itself.
    hosts: &'static [&'static str],
}

const SERVICES: &[Service] = &[
    Service {
        id: "claude",
        url: "https://claude.ai/",
        hosts: &["claude.ai", "anthropic.com", "claude.com"],
    },
    Service {
        id: "chatgpt",
        url: "https://chatgpt.com/",
        hosts: &["chatgpt.com", "openai.com", "oaistatic.com", "oaiusercontent.com"],
    },
    Service {
        id: "gemini",
        url: "https://gemini.google.com/",
        hosts: &["gemini.google.com", "google.com", "gstatic.com", "googleusercontent.com", "googleapis.com"],
    },
    Service {
        id: "perplexity",
        url: "https://www.perplexity.ai/",
        hosts: &["perplexity.ai"],
    },
];

/// Sign-in providers any service may redirect to.
const AUTH_HOSTS: &[&str] = &[
    "accounts.google.com",
    "appleid.apple.com",
    "login.microsoftonline.com",
    "login.live.com",
    "auth0.com",
    "auth.openai.com",
    "github.com",
    "challenges.cloudflare.com",
    "recaptcha.net",
];

pub fn is_service(id: &str) -> bool {
    SERVICES.iter().any(|s| s.id == id)
}

fn lookup(id: &str) -> Result<&'static Service, String> {
    SERVICES.iter().find(|s| s.id == id).ok_or_else(|| "unknown AI service".to_string())
}

fn label(id: &str) -> String {
    format!("aiweb-{id}")
}

fn host_matches(host: &str, suffix: &str) -> bool {
    host == suffix || host.strip_suffix(suffix).is_some_and(|p| p.ends_with('.'))
}

fn allowed(s: &Service, u: &Url) -> bool {
    match u.scheme() {
        "about" | "blob" | "data" => true,
        "https" => u.host_str().is_some_and(|h| {
            s.hosts.iter().chain(AUTH_HOSTS).any(|d| host_matches(h, d))
        }),
        _ => false,
    }
}

fn open_in_tab(app: &AppHandle, u: &Url) {
    if matches!(u.scheme(), "http" | "https") {
        let _ = app.emit_to(
            EventTarget::webview("ui"),
            "tab-open-request",
            serde_json::json!({ "url": u.as_str() }),
        );
    }
}

fn create(app: &AppHandle, s: &'static Service, rect: Rect) -> Result<(), String> {
    let window = app.get_window("main").ok_or("main window missing")?;
    let a_nav = app.clone();
    let a_new = app.clone();
    let url = Url::parse(s.url).map_err(|e| e.to_string())?;
    let builder = crate::shared_profile(WebviewBuilder::new(label(s.id), WebviewUrl::External(url)), app)
        .on_navigation(move |u| {
            if allowed(s, u) {
                true
            } else {
                open_in_tab(&a_nav, u);
                false
            }
        })
        .on_new_window(move |u, _features| {
            if allowed(s, &u) {
                NewWindowResponse::Allow
            } else {
                open_in_tab(&a_new, &u);
                NewWindowResponse::Deny
            }
        });
    let wv = window
        .add_child(
            builder,
            LogicalPosition::new(rect.x, rect.y),
            LogicalSize::new(rect.w.max(1.0), rect.h.max(1.0)),
        )
        .map_err(|e| e.to_string())?;
    crate::frame::install(app, &wv, rect.r);
    Ok(())
}

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    /// Corner radius (logical px), from the panel's CSS.
    r: f64,
}

fn place(app: &AppHandle, id: &str, r: Rect) {
    if let Some(wv) = app.get_webview(&label(id)) {
        crate::frame::place(app, &wv, r.x, r.y, r.w, r.h, r.r);
    }
}

/// Element fullscreen ended in the main window: show the wanted panel again.
pub fn reapply(app: &AppHandle) {
    let wanted = *WANTED.lock().unwrap();
    for (l, wv) in app.webviews() {
        if !l.starts_with("aiweb-") {
            continue;
        }
        match wanted {
            Some((id, r)) if l == label(id) => {
                place(app, id, r);
                let _ = wv.show();
            }
            _ => {
                let _ = wv.hide();
            }
        }
    }
}

fn hide_all(app: &AppHandle) {
    for (l, wv) in app.webviews() {
        if l.starts_with("aiweb-") {
            let _ = wv.hide();
        }
    }
}

/// What the UI asked for last: (visible service, its rect). Creation is
/// async, so a hide / move may arrive while a panel is still being created.
static WANTED: Mutex<Option<(&'static str, Rect)>> = Mutex::new(None);

/// Show one panel at the given rect (logical px, relative to the window) and
/// hide the others. Creates it on first use — async, because creating a
/// webview from a sync command deadlocks WebView2 (wry#583).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn aiweb_show(
    app: AppHandle,
    service: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: Option<f64>,
) -> Result<(), String> {
    vault::require_unlocked(&app)?;
    let s = lookup(&service)?;
    let r = Rect { x, y, w: width, h: height, r: crate::frame::radius(radius) };
    *WANTED.lock().unwrap() = Some((s.id, r));
    {
        let _one = crate::create_lock(&app).await;
        if app.get_webview(&label(s.id)).is_none() {
            if let Err(e) = create(&app, s, r) {
                crate::diag::log(format!("AI panel {} FAILED: {e}", s.id));
                return Err(e);
            }
            crate::diag::log(format!("AI panel {} created", s.id));
        }
    }
    // Still wanted (no hide / other service meanwhile)? Use the latest rect.
    let Some((id, r)) = *WANTED.lock().unwrap() else { return Ok(()) };
    if id != s.id {
        return Ok(());
    }
    place(&app, s.id, r);
    for (l, wv) in app.webviews() {
        if l.starts_with("aiweb-") && l != label(s.id) {
            let _ = wv.hide();
        }
    }
    if let Some(wv) = app.get_webview(&label(s.id)) {
        let _ = wv.show();
    }
    // A fullscreen video in the main window stays on top of everything.
    crate::frame::enforce(&app, "main");
    Ok(())
}

#[tauri::command]
pub fn aiweb_set_bounds(
    app: AppHandle,
    service: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: Option<f64>,
) -> Result<(), String> {
    let s = lookup(&service)?;
    let r = Rect { x, y, w: width, h: height, r: crate::frame::radius(radius) };
    if let Some((id, rect)) = WANTED.lock().unwrap().as_mut() {
        if *id == s.id {
            *rect = r;
        }
    }
    place(&app, s.id, r);
    Ok(())
}

#[tauri::command]
pub fn aiweb_hide_all(app: AppHandle) {
    *WANTED.lock().unwrap() = None;
    hide_all(&app);
}

#[tauri::command]
pub fn aiweb_reload(app: AppHandle, service: String) -> Result<(), String> {
    let s = lookup(&service)?;
    match app.get_webview(&label(s.id)) {
        Some(wv) => wv.reload().map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[derive(Serialize)]
pub struct PageCopy {
    title: String,
    url: String,
    text: String,
    truncated: bool,
}

/// Text of a normal tab, for "copy page + prompt to the clipboard".
#[tauri::command]
pub async fn aiweb_page_text(app: AppHandle, tab_id: u32) -> Result<Option<PageCopy>, String> {
    vault::require_unlocked(&app)?;
    Ok(crate::ai::fetch_page_text(&app, tab_id).await.map(|p| PageCopy {
        title: p.title,
        url: p.url,
        text: p.text,
        truncated: p.truncated,
    }))
}
