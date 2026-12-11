use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;
use tauri::utils::config::WindowEffectsConfig;
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::window::{Effect, WindowBuilder};
use tauri::{
    AppHandle, Emitter, EventTarget, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl,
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

/// Single place that decides where the (shared) browser profile lives.
/// Phase 3 will encrypt this directory.
fn profile_dir(app: &AppHandle) -> PathBuf {
    let base = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("popbro"));
    let dir = base.join("profile");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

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
    let window = app.get_window("main").ok_or("main window missing")?;
    let vp = *app.state::<ViewportState>().0.lock().unwrap();

    let a_load = app.clone();
    let a_nav = app.clone();
    let a_title = app.clone();
    let a_new = app.clone();

    let builder = WebviewBuilder::new(tab_label(id), WebviewUrl::External(url))
        .data_directory(profile_dir(app))
        .on_page_load(move |_wv, payload| {
            let loading = matches!(payload.event(), PageLoadEvent::Started);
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

    window
        .add_child(
            builder,
            LogicalPosition::new(vp.x, vp.y),
            LogicalSize::new(vp.w.max(1.0), vp.h.max(1.0)),
        )
        .map_err(|e| e.to_string())?;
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(ViewportState::default())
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
            set_viewport
        ])
        .setup(|app| {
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
                    .transparent(true)
                    .auto_resize(),
                LogicalPosition::new(0.0, 0.0),
                size,
            )?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running PopBro");
}
