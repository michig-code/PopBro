//! Bridge for PopBro's own DevTools (js/devtools.js): the Chrome DevTools
//! Protocol of a tab webview, reached through WebView2's
//! CallDevToolsProtocolMethod / DevToolsProtocolEventReceiver. The Edge
//! DevTools window itself stays disabled (see ctxmenu.rs).

use std::collections::HashSet;
use std::sync::Mutex;

use tauri::{AppHandle, Manager, Webview};

use crate::winctx::WinCtx;

const CALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// (tab webview label, CDP event) pairs that already have a receiver.
#[derive(Default)]
pub struct DevtoolsState(Mutex<HashSet<(String, String)>>);

/// Tab closed: its receivers are gone with its webview.
pub fn forget_tab(app: &AppHandle, label: &str) {
    app.state::<DevtoolsState>().0.lock().unwrap().retain(|(l, _)| l != label);
}

fn allowed_method(m: &str) -> bool {
    // Domains the PopBro DevTools use. Browser-level domains (Browser,
    // Target, SystemInfo …) are not reachable from the UI.
    const DOMAINS: &[&str] = &[
        "DOM.", "CSS.", "Overlay.", "Runtime.", "Network.", "Log.", "Page.", "Storage.", "DOMStorage.",
        "Emulation.", "Debugger.", "Console.", "Performance.",
    ];
    DOMAINS.iter().any(|d| m.starts_with(d)) && m.len() < 80 && m.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
}

/// Call a CDP method on tab `id`; returns the result object.
#[tauri::command]
pub async fn devtools_call(
    app: AppHandle,
    webview: Webview,
    id: u32,
    method: String,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let ctx = WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    if !allowed_method(&method) {
        return Err(format!("method not allowed: {method}"));
    }
    let wv = app.get_webview(&ctx.tab_label(id)).ok_or("tab missing")?;
    let params = params.unwrap_or_else(|| serde_json::json!({})).to_string();
    #[cfg(windows)]
    {
        let raw = tokio::time::timeout(CALL_TIMEOUT, win::call(&wv, method, params))
            .await
            .map_err(|_| "timeout".to_string())??;
        serde_json::from_str(&raw).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (wv, params, CALL_TIMEOUT);
        Err("DevTools are only available on Windows".into())
    }
}

/// Forward these CDP events of tab `id` to the UI as "devtools-event".
#[tauri::command]
pub fn devtools_listen(app: AppHandle, webview: Webview, id: u32, events: Vec<String>) -> Result<(), String> {
    let ctx = WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    let label = ctx.tab_label(id);
    let wv = app.get_webview(&label).ok_or("tab missing")?;
    let new: Vec<String> = {
        let state = app.state::<DevtoolsState>();
        let mut st = state.0.lock().unwrap();
        events
            .into_iter()
            .filter(|e| allowed_method(e) && st.insert((label.clone(), e.clone())))
            .collect()
    };
    if new.is_empty() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        let (a, ui) = (app.clone(), ctx.ui.clone());
        wv.with_webview(move |w| {
            for ev in new {
                if let Err(e) = win::listen(&a, &ui, id, &w, &ev) {
                    crate::diag::log(format!("devtools: listen {ev} failed: {e}"));
                }
            }
        })
        .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        let _ = (wv, new);
    }
    Ok(())
}

#[cfg(windows)]
mod win {
    use std::sync::{Arc, Mutex};

    use tauri::webview::PlatformWebview;
    use tauri::{AppHandle, Webview};
    use webview2_com::{take_pwstr, CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler};
    use windows::core::{HSTRING, PWSTR};

    pub async fn call(wv: &Webview, method: String, params: String) -> Result<String, String> {
        let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
        let tx = Arc::new(Mutex::new(Some(tx)));
        wv.with_webview(move |w| {
            let tx2 = tx.clone();
            let run = || -> windows::core::Result<()> {
                unsafe {
                    let core = w.controller().CoreWebView2()?;
                    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, json| {
                        let res = match hr {
                            Ok(()) => Ok(json),
                            Err(e) => Err(if json.is_empty() { e.to_string() } else { json }),
                        };
                        if let Some(tx) = tx2.lock().unwrap().take() {
                            let _ = tx.send(res);
                        }
                        Ok(())
                    }));
                    core.CallDevToolsProtocolMethod(&HSTRING::from(method.as_str()), &HSTRING::from(params.as_str()), &handler)
                }
            };
            if let Err(e) = run() {
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(Err(e.to_string()));
                }
            }
        })
        .map_err(|e| e.to_string())?;
        rx.await.map_err(|_| "devtools callback dropped".to_string())?
    }

    pub fn listen(app: &AppHandle, ui: &str, id: u32, w: &PlatformWebview, event: &str) -> windows::core::Result<()> {
        unsafe {
            let core = w.controller().CoreWebView2()?;
            let receiver = core.GetDevToolsProtocolEventReceiver(&HSTRING::from(event))?;
            let (a, ui, ev) = (app.clone(), ui.to_string(), event.to_string());
            let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut p = PWSTR::null();
                args.ParameterObjectAsJson(&mut p)?;
                let raw = if p.is_null() { String::new() } else { take_pwstr(p) };
                let params: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null);
                crate::emit_ui(&a, &ui, "devtools-event", serde_json::json!({ "id": id, "method": ev, "params": params }));
                Ok(())
            }));
            let mut token = 0i64;
            receiver.add_DevToolsProtocolEventReceived(&handler, &mut token)?;
        }
        Ok(())
    }
}
