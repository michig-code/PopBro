//! Own error pages ("no connection", "site not found", ...) with the small
//! "Signal Hop" mini game, which also runs on its own at popbro://game.
//! Windows: watches NavigationCompleted on every tab webview. On a network
//! failure the page from neterror.js is injected into WebView2's error page;
//! if that is refused it is shown with NavigateToString instead.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Webview};

pub const GAME_URL: &str = "popbro://game";

/// Tabs that currently show a page of ours through NavigateToString
/// (label -> url the address bar should show; for errors the failed url).
fn shown() -> &'static Mutex<HashMap<String, Shown>> {
    static S: OnceLock<Mutex<HashMap<String, Shown>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

#[derive(Clone)]
pub struct Shown {
    pub url: String,
    pub game: bool,
}

fn script(mode: &str, url: &str, kind: &str) -> String {
    let cfg = serde_json::json!({ "mode": mode, "url": url, "kind": kind });
    include_str!("neterror.js").replace("__CFG__", &cfg.to_string())
}

fn page(mode: &str, url: &str, kind: &str) -> String {
    // "</" must not end the inline script early
    let js = script(mode, url, kind).replace("</", "<\\/");
    format!("<!doctype html><html><head><meta charset=\"utf-8\"></head><body><script>{js}</script></body></html>")
}

/// Url to report to the UI: our NavigateToString pages report about:blank.
pub fn display_url(label: &str, url: &str) -> String {
    let mut g = shown().lock().unwrap();
    if url == "about:blank" || url.starts_with("data:text/html") {
        if let Some(s) = g.get(label) {
            return s.url.clone();
        }
    } else if !url.starts_with("chrome-error:") {
        g.remove(label);
    }
    url.to_string()
}

pub fn current(label: &str) -> Option<Shown> {
    shown().lock().unwrap().get(label).cloned()
}

/// Map WebView2's COREWEBVIEW2_WEB_ERROR_STATUS to a page kind; None = no page.
pub fn kind_of(status: i32) -> Option<&'static str> {
    Some(match status {
        1..=5 => "cert",
        6 | 12 => "refused",
        7 => "timeout",
        8 | 9 | 10 | 15 | 16 => "reset",
        11 => "offline",
        13 => "dns",
        18 => "proxy",
        0 => "other",
        _ => return None, // 14 cancelled, 17 auth (site shows its own prompt)
    })
}

/// Show the mini game in a tab webview.
pub fn show_game(wv: &Webview) -> Result<(), String> {
    navigate_to_string(wv, GAME_URL, true, page("game", "", ""))
}

fn navigate_to_string(wv: &Webview, url: &str, game: bool, html: String) -> Result<(), String> {
    shown()
        .lock()
        .unwrap()
        .insert(wv.label().to_string(), Shown { url: url.to_string(), game });
    #[cfg(windows)]
    {
        wv.with_webview(move |w| unsafe {
            if let Ok(core) = w.controller().CoreWebView2() {
                let _ = core.NavigateToString(&windows::core::HSTRING::from(html));
            }
        })
        .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = html;
        Ok(())
    }
}

/// A tab navigation failed without any HTTP answer: show our page.
pub fn on_failed(app: &AppHandle, label: &str, url: &str, status: i32) {
    use tauri::Manager;
    let Some(kind) = kind_of(status) else { return };
    if !url.starts_with("http") {
        return;
    }
    let Some(wv) = app.get_webview(label) else { return };
    crate::diag::log(format!("neterror: {label} {kind} ({status})"));
    #[cfg(windows)]
    win::inject(wv, url.to_string(), kind);
    #[cfg(not(windows))]
    let _ = (wv, kind);
}

pub fn install(app: &AppHandle, tab: &crate::winctx::TabRef, webview: &Webview) {
    #[cfg(windows)]
    {
        let (a, t) = (app.clone(), tab.clone());
        if let Err(e) = webview.with_webview(move |w| {
            if let Err(e) = win::hook(a, t, &w) {
                crate::diag::log(format!("neterror: hook failed: {e}"));
            }
        }) {
            crate::diag::log(format!("neterror: with_webview failed: {e}"));
        }
    }
    #[cfg(not(windows))]
    let _ = (app, tab, webview);
}

#[cfg(windows)]
mod win {
    use tauri::webview::PlatformWebview;
    use tauri::{AppHandle, Webview};
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{take_pwstr, ExecuteScriptCompletedHandler, NavigationCompletedEventHandler};
    use windows::core::{Interface, BOOL, HSTRING, PWSTR};

    use crate::winctx::TabRef;

    pub fn hook(app: AppHandle, tab: TabRef, w: &PlatformWebview) -> windows::core::Result<()> {
        unsafe {
            let core = w.controller().CoreWebView2()?;
            let handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let mut ok = BOOL(0);
                args.IsSuccess(&mut ok)?;
                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS(0);
                let _ = args.WebErrorStatus(&mut status);
                let mut http = 0i32;
                if let Ok(a2) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                    let _ = a2.HttpStatusCode(&mut http);
                }
                let mut p = PWSTR::null();
                let src = if sender.Source(&mut p).is_ok() && !p.is_null() { take_pwstr(p) } else { String::new() };
                let cancelled = status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
                // private windows: the HTTPS-only interstitial goes first
                if crate::private::nav_completed(&app, &tab, ok.as_bool(), cancelled, http, &src) {
                    return Ok(());
                }
                // a server answer (404, 500, downloads ...) is the site's own business
                if !ok.as_bool() && !cancelled && http == 0 {
                    super::on_failed(&app, &tab.label, &src, status.0);
                }
                Ok(())
            }));
            let mut token = 0i64;
            core.add_NavigationCompleted(&handler, &mut token)?;
        }
        Ok(())
    }

    /// Inject into WebView2's own error page (keeps url + history right);
    /// fall back to NavigateToString when the script does not run there.
    pub fn inject(wv: Webview, url: String, kind: &'static str) {
        let js = super::script("error", &url, kind);
        let wv2 = wv.clone();
        let _ = wv.with_webview(move |w| unsafe {
            let fallback = move || {
                let _ = super::navigate_to_string(&wv2, &url, false, super::page("error", &url, kind));
            };
            let Ok(core) = w.controller().CoreWebView2() else { return };
            let handler = ExecuteScriptCompletedHandler::create(Box::new(move |res, json| {
                if res.is_err() || json.trim() != "\"ok\"" {
                    crate::diag::log(format!("neterror: inject gave {json:?}, using own page"));
                    fallback();
                }
                Ok(())
            }));
            let _ = core.ExecuteScript(&HSTRING::from(js), &handler);
        });
    }
}
