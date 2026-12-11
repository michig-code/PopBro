mod ai;
mod ai_stream;
mod aiweb;
mod blocker;
mod blocker_rules;
mod paths;
mod scriptguard;
mod scriptguard_rules;
mod vault;
mod vault_crypto;

use std::sync::Mutex;

use serde::Serialize;
use tauri::utils::config::WindowEffectsConfig;
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::window::{Effect, WindowBuilder};
use tauri::{
    AppHandle, Emitter, EventTarget, LogicalPosition, LogicalSize, Manager, RunEvent, Url,
    WebviewUrl, WindowEvent,
};

#[derive(Serialize)]
struct AppInfo {
    name: String,
    version: String,
}

#[tauri::command]
fn app_info(app: AppHandle) -> AppInfo {
    let info = app.package_info();
    AppInfo {
        name: info.name.clone(),
        version: info.version.to_string(),
    }
}

/// Viewport rect (logical px) where tab webviews are placed.
#[derive(Default, Clone, Copy)]
struct Viewport {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Default)]
struct ViewportState(Mutex<Viewport>);

/// WebView2 args of every tab webview. All webviews sharing one data dir
/// must use identical args (else environment creation fails), so this is the
/// single source. The "ui" webview uses its own data dir (paths::ui_dir) and
/// thus its own WebView2 environment, which is also what lets the UI stay
/// alive while the tab profile is locked and its files are encrypted.
/// Setting args replaces wry's defaults, so they are repeated here.
pub(crate) const TAB_BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
--disk-cache-size=1 --media-cache-size=1";

fn tab_label(id: u32) -> String {
    format!("tab-{id}")
}

fn emit_ui<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    let _ = app.emit_to(EventTarget::webview("ui"), event, payload);
}

fn is_tab_label(label: &str) -> bool {
    label.starts_with("tab-")
}

/// Only plain web URLs may be loaded in tabs.
fn parse_web_url(url: &str) -> Result<Url, String> {
    let u = Url::parse(url).map_err(|e| e.to_string())?;
    match u.scheme() {
        "http" | "https" => Ok(u),
        s => Err(format!("scheme not allowed: {s}")),
    }
}

fn create_tab_webview(app: &AppHandle, id: u32, url: Url) -> Result<(), String> {
    vault::require_unlocked(app)?;
    let window = app.get_window("main").ok_or("main window missing")?;
    let vp = *app.state::<ViewportState>().0.lock().unwrap();

    let a_load = app.clone();
    let a_nav = app.clone();
    let a_title = app.clone();
    let a_new = app.clone();

    let builder = WebviewBuilder::new(tab_label(id), WebviewUrl::External(url))
        .data_directory(paths::profile_dir(app))
        .additional_browser_args(TAB_BROWSER_ARGS)
        .on_page_load(move |_wv, payload| {
            let loading = matches!(payload.event(), PageLoadEvent::Started);
            if loading {
                blocker::reset_tab(&a_load, id);
                scriptguard::reset_tab(&a_load, id);
            }
            emit_ui(
                &a_load,
                "tab-url",
                serde_json::json!({ "id": id, "url": payload.url().as_str() }),
            );
            emit_ui(
                &a_load,
                "tab-loading",
                serde_json::json!({ "id": id, "loading": loading }),
            );
        })
        .on_navigation(move |u| {
            // Script guard: risky URLs are stopped before the page loads.
            if !scriptguard::check_navigation(&a_nav, id, u) {
                return false;
            }
            // Keep the address bar in sync for in-page / SPA navigations too.
            emit_ui(
                &a_nav,
                "tab-url",
                serde_json::json!({ "id": id, "url": u.as_str() }),
            );
            matches!(u.scheme(), "http" | "https" | "about" | "blob" | "data")
        })
        .on_document_title_changed(move |_wv, title| {
            emit_ui(
                &a_title,
                "tab-title",
                serde_json::json!({ "id": id, "title": title }),
            );
        })
        .on_new_window(move |u, _features| {
            emit_ui(
                &a_new,
                "tab-open-request",
                serde_json::json!({ "url": u.as_str() }),
            );
            NewWindowResponse::Deny
        });

    let webview = window
        .add_child(
            builder,
            LogicalPosition::new(vp.x, vp.y),
            LogicalSize::new(vp.w.max(1.0), vp.h.max(1.0)),
        )
        .map_err(|e| e.to_string())?;
    blocker::install(app, id, &webview);
    Ok(())
}

/// Hide every tab webview except `keep` (if any).
fn show_only(app: &AppHandle, keep: Option<u32>) {
    let keep_label = keep.map(tab_label);
    for (label, wv) in app.webviews() {
        if !is_tab_label(&label) {
            continue;
        }
        if Some(&label) == keep_label.as_ref() {
            let _ = wv.show();
        } else {
            let _ = wv.hide();
        }
    }
}

#[tauri::command]
fn tab_create(app: AppHandle, id: u32, url: String) -> Result<(), String> {
    if url.is_empty() || url == "popbro://newtab" {
        return Ok(()); // start page is rendered by the UI itself
    }
    let u = parse_web_url(&url)?;
    create_tab_webview(&app, id, u)?;
    show_only(&app, Some(id));
    Ok(())
}

#[tauri::command]
fn tab_navigate(app: AppHandle, id: u32, url: String) -> Result<(), String> {
    let u = parse_web_url(&url)?;
    match app.get_webview(&tab_label(id)) {
        Some(wv) => wv.navigate(u).map_err(|e| e.to_string())?,
        None => create_tab_webview(&app, id, u)?,
    }
    show_only(&app, Some(id));
    Ok(())
}

fn with_tab<F: FnOnce(&tauri::Webview) -> tauri::Result<()>>(
    app: &AppHandle,
    id: u32,
    f: F,
) -> Result<(), String> {
    match app.get_webview(&tab_label(id)) {
        Some(wv) => f(&wv).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[tauri::command]
fn tab_back(app: AppHandle, id: u32) -> Result<(), String> {
    with_tab(&app, id, |wv| wv.eval("history.back()"))
}

#[tauri::command]
fn tab_forward(app: AppHandle, id: u32) -> Result<(), String> {
    with_tab(&app, id, |wv| wv.eval("history.forward()"))
}

#[tauri::command]
fn tab_reload(app: AppHandle, id: u32) -> Result<(), String> {
    with_tab(&app, id, |wv| wv.reload())
}

#[tauri::command]
fn tab_show(app: AppHandle, id: u32) {
    show_only(&app, Some(id));
}

#[tauri::command]
fn tab_hide_all(app: AppHandle) {
    show_only(&app, None);
}

#[tauri::command]
fn tab_close(app: AppHandle, id: u32) -> Result<(), String> {
    blocker::forget_tab(&app, id);
    scriptguard::forget_tab(&app, id);
    with_tab(&app, id, |wv| wv.close())
}

#[tauri::command]
fn set_viewport(app: AppHandle, x: f64, y: f64, width: f64, height: f64) {
    *app.state::<ViewportState>().0.lock().unwrap() = Viewport {
        x,
        y,
        w: width,
        h: height,
    };
    for (label, wv) in app.webviews() {
        if is_tab_label(&label) {
            let _ = wv.set_position(LogicalPosition::new(x, y));
            let _ = wv.set_size(LogicalSize::new(width.max(1.0), height.max(1.0)));
        }
    }
}

/// One tab webview rect (logical px) of a split layout.
#[derive(serde::Deserialize)]
struct PaneRect {
    id: u32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// Show exactly the listed tab webviews at the given rects and hide all
/// others. An empty list hides every tab (the UI shows a placeholder).
#[tauri::command]
fn set_layout(app: AppHandle, panes: Vec<PaneRect>) {
    for (label, wv) in app.webviews() {
        if !is_tab_label(&label) {
            continue;
        }
        match panes.iter().find(|p| tab_label(p.id) == label) {
            Some(p) => {
                let _ = wv.set_position(LogicalPosition::new(p.x, p.y));
                let _ = wv.set_size(LogicalSize::new(p.width.max(1.0), p.height.max(1.0)));
                let _ = wv.show();
            }
            None => {
                let _ = wv.hide();
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(ViewportState::default())
        .manage(vault::VaultState::default())
        .manage(blocker::BlockerState::default())
        .manage(scriptguard::GuardState::default())
        .manage(ai::AiState::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            tab_create,
            tab_navigate,
            tab_back,
            tab_forward,
            tab_reload,
            tab_show,
            tab_hide_all,
            tab_close,
            set_viewport,
            set_layout,
            ai::ai_get_config,
            ai::ai_set_config,
            ai::ai_set_key,
            ai::ai_clear_key,
            ai::ai_chat,
            ai::ai_cancel,
            aiweb::aiweb_show,
            aiweb::aiweb_set_bounds,
            aiweb::aiweb_hide_all,
            aiweb::aiweb_reload,
            aiweb::aiweb_page_text,
            blocker::blocker_set_enabled,
            blocker::blocker_status,
            scriptguard::guard_status,
            scriptguard::guard_set_enabled,
            scriptguard::guard_proceed,
            scriptguard::guard_back,
            vault::vault_status,
            vault::vault_setup,
            vault::vault_unlock,
            vault::vault_lock,
            vault::vault_change_password,
            vault::bookmarks_list,
            vault::bookmark_add,
            vault::bookmark_remove,
            vault::bookmark_is
        ])
        .on_window_event(|window, event| {
            // Encrypt the profile before the main window goes away.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" && vault::begin_exit(window.app_handle()) {
                    api.prevent_close();
                }
            }
        })
        .setup(|app| {
            vault::init(app.handle());
            let window = WindowBuilder::new(app, "main")
                .title("PopBro")
                .inner_size(1280.0, 800.0)
                .min_inner_size(800.0, 500.0)
                .decorations(false)
                .transparent(true)
                .shadow(true)
                .center()
                .effects(WindowEffectsConfig {
                    effects: vec![Effect::Acrylic],
                    ..Default::default()
                })
                .build()?;

            let size = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);
            window.add_child(
                WebviewBuilder::new("ui", WebviewUrl::App("index.html".into()))
                    .data_directory(paths::ui_dir(app.handle()))
                    .transparent(true)
                    .auto_resize(),
                LogicalPosition::new(0.0, 0.0),
                size,
            )?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building PopBro")
        .run(|app, event| {
            if let RunEvent::ExitRequested { api, .. } = event {
                if vault::begin_exit(app) {
                    api.prevent_exit();
                }
            }
        });
}
