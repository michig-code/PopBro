//! Tab commands of the Android UI. Each forwards to the Kotlin plugin, which
//! owns the native WebViews (see plugin-tabs/android/.../TabsPlugin.kt).

use serde_json::{json, Value};
use tauri::{AppHandle, Runtime, Url};
use tauri_plugin_popbro_tabs::NativeExt;

use crate::{guard, vault};

async fn call<R: Runtime>(app: &AppHandle<R>, cmd: &str, payload: Value) -> Result<Value, String> {
    app.native().call::<Value>(cmd, payload).await
}

/// Only plain web URLs may be loaded in tabs; private tabs are HTTPS-only.
fn web_url(url: &str, private: bool) -> Result<Url, String> {
    let mut u = Url::parse(url).map_err(|e| e.to_string())?;
    match u.scheme() {
        "https" => {}
        "http" if private => {
            let _ = u.set_scheme("https");
        }
        "http" => {}
        s => return Err(format!("scheme not allowed: {s}")),
    }
    Ok(u)
}

/// Typed / bookmarked URLs go through the script guard here (links clicked
/// inside pages are checked in Kotlin through the same Rust rules).
/// Returns `{guard: verdict}` instead of loading when the URL looks risky.
fn guard_check(app: &AppHandle, u: &Url) -> Option<Value> {
    if vault::setting_bool(app, "guard.enabled") == Some(false) {
        return None;
    }
    let v = guard::check_url(u.as_str());
    (v["warn"] == true).then(|| json!({ "guard": v, "url": u.as_str() }))
}

#[tauri::command]
pub async fn tab_create(app: AppHandle, id: u32, url: String, private: bool) -> Result<Value, String> {
    vault::require_unlocked(&app)?;
    if url.is_empty() || url == "popbro://newtab" {
        // Start page is drawn by the UI; the WebView is made on first navigation.
        return Ok(Value::Null);
    }
    let u = web_url(&url, private)?;
    if let Some(g) = guard_check(&app, &u) {
        call(&app, "create", json!({ "id": id, "url": null, "incognito": private })).await?;
        return Ok(g);
    }
    call(&app, "create", json!({ "id": id, "url": u.as_str(), "incognito": private })).await?;
    Ok(Value::Null)
}

#[tauri::command]
pub async fn tab_navigate(app: AppHandle, id: u32, url: String, private: bool, exists: bool) -> Result<Value, String> {
    vault::require_unlocked(&app)?;
    let u = web_url(&url, private)?;
    if !exists {
        call(&app, "create", json!({ "id": id, "url": null, "incognito": private })).await?;
    }
    if let Some(g) = guard_check(&app, &u) {
        return Ok(g);
    }
    call(&app, "navigate", json!({ "id": id, "url": u.as_str() })).await?;
    Ok(Value::Null)
}

#[tauri::command]
pub async fn guard_proceed(app: AppHandle, id: u32, url: String) -> Result<(), String> {
    let u = web_url(&url, false)?;
    call(&app, "guardProceed", json!({ "id": id, "url": u.as_str() })).await.map(|_| ())
}

#[tauri::command]
pub async fn tab_back(app: AppHandle, id: u32) -> Result<bool, String> {
    let r = call(&app, "back", json!({ "id": id })).await?;
    Ok(r["went"].as_bool().unwrap_or(false))
}

#[tauri::command]
pub async fn tab_forward(app: AppHandle, id: u32) -> Result<(), String> {
    call(&app, "forward", json!({ "id": id })).await.map(|_| ())
}

#[tauri::command]
pub async fn tab_reload(app: AppHandle, id: u32) -> Result<(), String> {
    call(&app, "reload", json!({ "id": id })).await.map(|_| ())
}

#[tauri::command]
pub async fn tab_stop(app: AppHandle, id: u32) -> Result<(), String> {
    call(&app, "stop", json!({ "id": id })).await.map(|_| ())
}

#[tauri::command]
pub async fn tab_show(app: AppHandle, id: u32) -> Result<(), String> {
    call(&app, "show", json!({ "id": id })).await.map(|_| ())
}

#[tauri::command]
pub async fn tab_hide_all(app: AppHandle) -> Result<(), String> {
    call(&app, "hideAll", json!({})).await.map(|_| ())
}

#[tauri::command]
pub async fn tab_close(app: AppHandle, id: u32) -> Result<(), String> {
    call(&app, "close", json!({ "id": id })).await.map(|_| ())
}

#[tauri::command]
pub async fn tab_close_all(app: AppHandle) -> Result<(), String> {
    call(&app, "closeAll", json!({})).await.map(|_| ())
}

#[tauri::command]
pub async fn tab_snapshot(app: AppHandle, id: u32, scale: Option<f64>) -> Result<String, String> {
    let r = call(&app, "snapshot", json!({ "id": id, "scale": scale.unwrap_or(0.5) })).await?;
    Ok(r["data"].as_str().unwrap_or_default().to_string())
}

#[tauri::command]
pub async fn tab_set_desktop(app: AppHandle, id: u32, enabled: bool) -> Result<(), String> {
    call(&app, "setDesktop", json!({ "id": id, "enabled": enabled })).await.map(|_| ())
}

#[tauri::command]
pub async fn set_viewport(app: AppHandle, x: f64, y: f64, width: f64, height: f64) -> Result<(), String> {
    call(&app, "setViewport", json!({ "x": x, "y": y, "width": width, "height": height })).await.map(|_| ())
}

/// Tracker blocker / script guard on-off (persisted in the vault).
#[tauri::command]
pub async fn protection_set(app: AppHandle, blocker: Option<bool>, guard: Option<bool>) -> Result<(), String> {
    if let Some(b) = blocker {
        call(&app, "setBlocker", json!({ "enabled": b })).await?;
        let _ = vault::set_setting_json(&app, "blocker.enabled", Value::Bool(b));
    }
    if let Some(g) = guard {
        call(&app, "setGuard", json!({ "enabled": g })).await?;
        let _ = vault::set_setting_json(&app, "guard.enabled", Value::Bool(g));
    }
    Ok(())
}

/// Push the saved protection switches to Kotlin (after unlock).
pub async fn apply_protection(app: &AppHandle) {
    let b = vault::setting_bool(app, "blocker.enabled").unwrap_or(true);
    let g = vault::setting_bool(app, "guard.enabled").unwrap_or(true);
    let _ = call(app, "setBlocker", json!({ "enabled": b })).await;
    let _ = call(app, "setGuard", json!({ "enabled": g })).await;
}

#[tauri::command]
pub async fn app_exit(app: AppHandle) -> Result<(), String> {
    call(&app, "exitApp", json!({})).await.map(|_| ())
}

#[tauri::command]
pub async fn set_bars(app: AppHandle, dark: bool) -> Result<(), String> {
    call(&app, "setBars", json!({ "dark": dark })).await.map(|_| ())
}

#[tauri::command]
pub async fn share_url(app: AppHandle, url: String) -> Result<(), String> {
    call(&app, "share", json!({ "id": 0, "url": url })).await.map(|_| ())
}

#[tauri::command]
pub async fn pick_files(app: AppHandle) -> Result<(), String> {
    call(&app, "pickFiles", json!({})).await.map(|_| ())
}

#[tauri::command]
pub async fn clear_browsing_data(app: AppHandle) -> Result<(), String> {
    call(&app, "clearBrowsingData", json!({})).await.map(|_| ())
}

/// Visible text of a tab for the AI ("summarize this page").
pub async fn page_text(app: &AppHandle, id: u32) -> Option<crate::ai_stream::PageText> {
    let r = call(app, "evaluate", json!({ "id": id, "script": crate::ai_stream::PAGE_SCRIPT })).await.ok()?;
    crate::ai_stream::parse_page_result(r["result"].as_str()?)
}

/// Small Kotlin features (downloads, find in page, keyboard, clipboard)
/// that need no Rust logic go through this one whitelisted command.
#[tauri::command]
pub async fn native_call(app: AppHandle, cmd: String, args: Value) -> Result<Value, String> {
    const ALLOWED: &[&str] = &[
        "setKeyboard",
        "find",
        "findNext",
        "copyText",
        "setZoom",
        "downloadUrl",
        "downloadStart",
        "downloadCancel",
        "downloadRemove",
        "downloadsClear",
        "downloadsList",
        "downloadOpen",
        "downloadsFolder",
    ];
    if !ALLOWED.contains(&cmd.as_str()) {
        return Err(format!("not allowed: {cmd}"));
    }
    vault::require_unlocked(&app)?;
    if cmd == "downloadUrl" {
        let url = args["url"].as_str().unwrap_or_default();
        web_url(url, false)?;
    }
    let args = if args.is_object() { args } else { json!({}) };
    call(&app, &cmd, args).await
}
