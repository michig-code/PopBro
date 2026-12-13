mod ai;
mod ai_stream;
mod aiweb;
mod backdrop;
mod blocker;
mod browsing;
mod import;
mod blocker_rules;
mod crx;
mod ctxmenu;
mod devtools;
mod diag;
mod downloads;
mod dpapi;
mod ext;
mod extmanifest;
mod frame;
mod netchain;
mod neterror;
mod omni;
mod paths;
mod perf;
mod pip;
mod pwfill;
mod private;
mod private_net;
mod private_rules;
mod scriptguard;
mod snapshot;
mod speech;
mod scriptguard_rules;
mod siteinfo;
mod tor;
mod tor_rules;
mod vault;
mod vault_crypto;
mod winctx;

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;
use tauri::utils::config::WindowEffectsConfig;
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::window::{Effect, WindowBuilder};
use tauri::{
    AppHandle, Emitter, EventTarget, LogicalPosition, LogicalSize, Manager, RunEvent, Url, Webview,
    WebviewUrl, WindowEvent,
};

use winctx::WinCtx;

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
    /// Corner radius (logical px) of the page frame, from the UI's CSS.
    r: f64,
}

/// What the UI last asked to be visible in a window. Tab webviews are created
/// asynchronously (off the main thread), so a `tab_show` / `set_layout` can
/// arrive before the webview exists; the new webview then applies this.
#[derive(Clone)]
enum Desired {
    Only(Option<u32>),
    Panes(Vec<PaneRect>),
}

#[derive(Default)]
struct WinView {
    viewport: Viewport,
    desired: Option<Desired>,
}

/// Viewport + desired visibility per window label ("main", "private-1", …).
#[derive(Default)]
struct ViewportState(Mutex<HashMap<String, WinView>>);

fn viewport_of(app: &AppHandle, window: &str) -> Viewport {
    app.state::<ViewportState>().0.lock().unwrap().get(window).map(|w| w.viewport).unwrap_or_default()
}

fn set_desired(app: &AppHandle, window: &str, d: Desired) {
    app.state::<ViewportState>().0.lock().unwrap().entry(window.to_string()).or_default().desired = Some(d);
}

/// Serialises tab webview creation (check-then-create must not race).
#[derive(Default)]
struct CreateLock(tokio::sync::Mutex<()>);

pub(crate) async fn create_lock(app: &AppHandle) -> tokio::sync::MutexGuard<'_, ()> {
    app.state::<CreateLock>().inner().0.lock().await
}

/// WebView2 args of the shared environment (chrome + normal tabs). All
/// webviews sharing one data dir must use identical args and environment
/// options (else environment creation fails), so `shared_env` is the single
/// source. Tabs use a separate named profile inside it (`shared_profile`), so
/// the chrome stays alive while the tab profile is locked and encrypted.
/// Setting args replaces wry's defaults, so they are repeated here.
pub(crate) const TAB_BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
--disk-cache-size=1 --media-cache-size=1";

/// Environment options of the one shared WebView2 environment. Every webview
/// on `paths::webview_dir` (UI, tabs, AI web panels, cookie importer) MUST be
/// built through this, because webviews sharing a data dir need identical
/// environment options.
pub(crate) fn shared_env<R: tauri::Runtime>(builder: WebviewBuilder<R>, app: &AppHandle<R>) -> WebviewBuilder<R> {
    builder
        .data_directory(paths::webview_dir(app))
        .additional_browser_args(TAB_BROWSER_ARGS)
        .browser_extensions_enabled(true)
}

/// Tab profile inside the shared environment: every webview showing web
/// content on the normal (encrypted) profile MUST be built through this.
pub(crate) fn shared_profile(builder: WebviewBuilder<tauri::Wry>, app: &AppHandle) -> WebviewBuilder<tauri::Wry> {
    let builder = shared_env(builder, app).profile_identifier(paths::TAB_PROFILE_ID);
    // wry loads every entry of extensions_path after creating the webview and
    // FAILS the whole creation on any error there (missing dir, stray file,
    // WebView2 runtime without ICoreWebView2Profile7). Only pass it when there
    // is something to load. (Not an environment option, so this may differ
    // between webviews sharing the profile.)
    if ext::has_extensions(app) {
        builder.extensions_path(paths::extensions_dir(app))
    } else {
        builder
    }
}

/// Event to one window's UI webview ("ui" / "pui-{n}").
pub(crate) fn emit_ui<S: Serialize + Clone>(app: &AppHandle, ui: &str, event: &str, payload: S) {
    let _ = app.emit_to(EventTarget::webview(ui), event, payload);
}

/// The calling UI webview decides which window's tabs a command acts on.
fn ctx_of(webview: &Webview) -> Result<WinCtx, String> {
    WinCtx::from_ui(webview.label()).ok_or_else(|| "not allowed from this webview".to_string())
}

/// Only plain web URLs may be loaded in tabs.
fn parse_web_url(url: &str) -> Result<Url, String> {
    let u = Url::parse(url).map_err(|e| e.to_string())?;
    match u.scheme() {
        "http" | "https" => Ok(u),
        // Options pages of installed extensions (WebView2 serves chrome-extension://<id>/…)
        "chrome-extension" if u.host_str().is_some_and(crx::is_store_id) => Ok(u),
        s => Err(format!("scheme not allowed: {s}")),
    }
}

/// Creates a tab webview. Must NOT run on the main thread (WebView2 creation
/// from a sync command / event handler deadlocks, see wry#583): call it from
/// async commands or tasks only.
pub(crate) fn create_tab_webview(app: &AppHandle, ctx: &WinCtx, id: u32, url: Url) -> Result<Webview, String> {
    let started = std::time::Instant::now();
    let kind = diag::url_kind(url.as_str());
    let res = create_tab_webview_inner(app, ctx, id, url);
    match &res {
        Ok(_) => diag::log(format!(
            "tab webview {} created ({kind}) in {} ms",
            ctx.tab_label(id),
            started.elapsed().as_millis()
        )),
        Err(e) => diag::log(format!("tab webview {} FAILED ({kind}): {e}", ctx.tab_label(id))),
    }
    res
}

fn create_tab_webview_inner(app: &AppHandle, ctx: &WinCtx, id: u32, url: Url) -> Result<Webview, String> {
    vault::require_unlocked(app)?;
    let window = app.get_window(&ctx.window).ok_or("window missing")?;
    let vp = viewport_of(app, &ctx.window);
    let tab = ctx.tab(id);
    // Private windows: own ephemeral profile + environment (proxy / DoH args).
    let (data_dir, args, incognito) = match ctx.private {
        None => (std::path::PathBuf::new(), String::new(), false), // see shared_profile()
        Some(n) => private::webview_profile(app, n)?,
    };

    let (a_load, t_load) = (app.clone(), tab.clone());
    let (a_nav, t_nav) = (app.clone(), tab.clone());
    let (a_title, t_title) = (app.clone(), tab.clone());
    let (a_new, t_new) = (app.clone(), tab.clone());

    let builder = WebviewBuilder::new(tab.label.clone(), WebviewUrl::External(url));
    // Normal tabs share the extension-enabled environment; private ones have their own.
    let builder = if ctx.private.is_none() {
        shared_profile(builder, app)
    } else {
        builder.data_directory(data_dir).additional_browser_args(&args).incognito(incognito)
    };
    let builder = builder
        .on_page_load(move |_wv, payload| {
            diag::main_op("on_page_load");
            let loading = matches!(payload.event(), PageLoadEvent::Started);
            if loading {
                blocker::reset_tab(&a_load, &t_load);
                scriptguard::reset_tab(&a_load, &t_load);
            }
            emit_ui(
                &a_load,
                &t_load.ui,
                "tab-url",
                serde_json::json!({ "id": t_load.id, "url": neterror::display_url(&t_load.label, payload.url().as_str()) }),
            );
            emit_ui(
                &a_load,
                &t_load.ui,
                "tab-loading",
                serde_json::json!({ "id": t_load.id, "loading": loading }),
            );
        })
        .on_navigation(move |u| {
            diag::main_op("on_navigation");
            diag::log(format!("navigate {} -> {}", t_nav.label, diag::url_kind(u.as_str())));
            // Mini player closed: bring the window back, keep the page.
            if pip::is_restore(u.host_str(), u.path()) {
                pip::restore(&a_nav, &t_nav);
                return false;
            }
            // "Add to PopBro" button on Chrome Web Store pages (normal windows only).
            if t_nav.private.is_none() {
                if let Some(id) = crx::store_button_id(u.host_str(), u.path()) {
                    emit_ui(&a_nav, &t_nav.ui, "ext-store-install", serde_json::json!({ "id": id }));
                    return false;
                }
            }
            // Private windows: HTTPS-only upgrade + cookie question first.
            if t_nav.private.is_some() && !private::on_navigation(&a_nav, &t_nav, u) {
                return false;
            }
            // Script guard: risky URLs are stopped before the page loads.
            if !scriptguard::check_navigation(&a_nav, &t_nav, u) {
                diag::log(format!("navigation blocked by script guard: {}", diag::url_kind(u.as_str())));
                return false;
            }
            // Keep the address bar in sync for in-page / SPA navigations too.
            emit_ui(
                &a_nav,
                &t_nav.ui,
                "tab-url",
                serde_json::json!({ "id": t_nav.id, "url": neterror::display_url(&t_nav.label, u.as_str()) }),
            );
            siteinfo::note_url(&a_nav, &t_nav, u.as_str());
            matches!(u.scheme(), "http" | "https" | "about" | "blob" | "data")
                || (u.scheme() == "chrome-extension" && t_nav.private.is_none())
        })
        .on_document_title_changed(move |_wv, title| {
            diag::main_op("on_document_title_changed");
            emit_ui(
                &a_title,
                &t_title.ui,
                "tab-title",
                serde_json::json!({ "id": t_title.id, "title": title }),
            );
        })
        .on_new_window(move |u, _features| {
            diag::main_op("on_new_window");
            // per-site "Popups: blocken"
            if siteinfo::popups_blocked(&a_new, &t_new) {
                return NewWindowResponse::Deny;
            }
            emit_ui(
                &a_new,
                &t_new.ui,
                "tab-open-request",
                serde_json::json!({ "url": u.as_str() }),
            );
            NewWindowResponse::Deny
        });


    // Performance limiter: frame-rate cap for page animations (off = untouched).
    let builder = builder.initialization_script(perf::fps_script());
    // Video mini player button (all frames, so embedded videos get it too).
    let builder = builder.initialization_script_for_all_frames(pip::script());
    let builder = if ctx.private.is_none() {
        builder.initialization_script(crx::STORE_BUTTON_JS).initialization_script(pwfill::SCRIPT)
    } else {
        builder
    };

    // Tor-mode private windows: no WebRTC in any frame.
    let builder = match ctx.private.and_then(|n| private::tab_init_script(app, n)) {
        Some(js) => builder.initialization_script_for_all_frames(js),
        None => builder,
    };

    let webview = window
        .add_child(
            builder,
            LogicalPosition::new(vp.x, vp.y),
            LogicalSize::new(vp.w.max(1.0), vp.h.max(1.0)),
        )
        .map_err(|e| e.to_string())?;
    frame::install(app, &webview, vp.r);
    blocker::install(app, &tab, &webview);
    neterror::install(app, &tab, &webview);
    ctxmenu::install(app, ctx, Some(id), &webview);
    downloads::install(app, ctx, &webview);
    perf::install(app, &tab, &webview);
    if ctx.private.is_none() {
        pwfill::install(app, &tab, &webview);
    }
    browsing::on_tab_created(app, &webview);
    siteinfo::install(app, &tab, &webview);
    Ok(webview)
}

/// Hide every tab webview of the window except `keep` (if any).
pub(crate) fn show_only(app: &AppHandle, ctx: &WinCtx, keep: Option<u32>) {
    // A split layout may have shrunk the kept tab to half the page: always put
    // it back on the full viewport rect before showing it.
    let vp = app
        .state::<ViewportState>()
        .0
        .lock()
        .unwrap()
        .get(&ctx.window)
        .map(|w| w.viewport);
    for (label, wv) in app.webviews() {
        let Some(id) = ctx.tab_id(&label) else { continue };
        if Some(id) == keep {
            if let Some(v) = vp {
                if v.w > 1.0 && v.h > 1.0 {
                    frame::place(app, &wv, v.x, v.y, v.w, v.h, v.r);
                }
            }
            let _ = wv.show();
        } else {
            let _ = wv.hide();
        }
    }
    frame::enforce(app, &ctx.window);
}

/// Apply the panes of a split layout to the window's tab webviews.
fn apply_panes(app: &AppHandle, ctx: &WinCtx, panes: &[PaneRect]) {
    for (label, wv) in app.webviews() {
        let Some(id) = ctx.tab_id(&label) else { continue };
        match panes.iter().find(|p| p.id == id) {
            Some(p) => {
                frame::place(app, &wv, p.x, p.y, p.width, p.height, frame::radius(p.radius));
                let _ = wv.show();
            }
            None => {
                let _ = wv.hide();
            }
        }
    }
    frame::enforce(app, &ctx.window);
}

/// A tab webview was just created: show/hide according to what the UI
/// asked for last (it may have asked before the webview existed).
fn apply_desired(app: &AppHandle, ctx: &WinCtx, fallback: u32) {
    let d = app.state::<ViewportState>().0.lock().unwrap().get(&ctx.window).and_then(|w| w.desired.clone());
    match d {
        Some(Desired::Panes(p)) => apply_panes(app, ctx, &p),
        Some(Desired::Only(keep)) => show_only(app, ctx, keep),
        None => show_only(app, ctx, Some(fallback)),
    }
}

/// Element fullscreen ended in `window`: put the tab views back where the UI
/// laid them out (viewport rect / split panes).
pub(crate) fn relayout(app: &AppHandle, window: &str) {
    let ctx = if window == "main" {
        WinCtx::main()
    } else {
        match window.strip_prefix("private-").and_then(|n| n.parse().ok()) {
            Some(n) => WinCtx::private(n),
            None => return,
        }
    };
    let (vp, d) = {
        let s = app.state::<ViewportState>();
        let s = s.0.lock().unwrap();
        let w = s.get(window);
        (w.map(|w| w.viewport).unwrap_or_default(), w.and_then(|w| w.desired.clone()))
    };
    for (label, wv) in app.webviews() {
        if ctx.tab_id(&label).is_some() {
            frame::place(app, &wv, vp.x, vp.y, vp.w, vp.h, vp.r);
        }
    }
    match d {
        Some(Desired::Panes(p)) => apply_panes(app, &ctx, &p),
        Some(Desired::Only(keep)) => show_only(app, &ctx, keep),
        None => {}
    }
}

/// Load `u` in a normal-window tab, creating its webview if needed.
/// Runs on a tokio worker (async command), never on the main thread.
async fn open_in_tab(app: &AppHandle, ctx: &WinCtx, id: u32, u: Url) -> Result<(), String> {
    let _one = create_lock(app).await;
    match app.get_webview(&ctx.tab_label(id)) {
        Some(wv) => wv.navigate(u).map_err(|e| e.to_string()),
        None => {
            create_tab_webview(app, ctx, id, u)?;
            apply_desired(app, ctx, id);
            Ok(())
        }
    }
}

/// popbro://game: the mini game of the error pages, in a tab of its own.
async fn open_game(app: &AppHandle, ctx: &WinCtx, id: u32) -> Result<(), String> {
    let _one = create_lock(app).await;
    let wv = match app.get_webview(&ctx.tab_label(id)) {
        Some(wv) => wv,
        None => {
            let wv = create_tab_webview(app, ctx, id, Url::parse("about:blank").unwrap())?;
            apply_desired(app, ctx, id);
            wv
        }
    };
    neterror::show_game(&wv)
}

// Commands that create webviews MUST be async: Tauri runs sync commands on the
// main thread inside a WebView2 callback, and creating a WebView2 controller
// there deadlocks the whole app (wry#583) — the "everything hangs" bug.
#[tauri::command]
async fn tab_create(app: AppHandle, webview: Webview, id: u32, url: String) -> Result<(), String> {
    let ctx = ctx_of(&webview)?;
    if url.is_empty() || url == "popbro://newtab" {
        return Ok(()); // start page is rendered by the UI itself
    }
    if url == neterror::GAME_URL {
        return open_game(&app, &ctx, id).await;
    }
    let u = parse_web_url(&url)?;
    if ctx.private.is_some() {
        return private::navigate_tab(&app, &ctx, id, u).await;
    }
    open_in_tab(&app, &ctx, id, u).await
}

#[tauri::command]
async fn tab_navigate(app: AppHandle, webview: Webview, id: u32, url: String) -> Result<(), String> {
    let ctx = ctx_of(&webview)?;
    if url == neterror::GAME_URL {
        return open_game(&app, &ctx, id).await;
    }
    let u = parse_web_url(&url)?;
    if ctx.private.is_some() {
        return private::navigate_tab(&app, &ctx, id, u).await;
    }
    open_in_tab(&app, &ctx, id, u).await
}

fn with_tab<F: FnOnce(&Webview) -> tauri::Result<()>>(
    app: &AppHandle,
    webview: &Webview,
    id: u32,
    f: F,
) -> Result<(), String> {
    let ctx = ctx_of(webview)?;
    match app.get_webview(&ctx.tab_label(id)) {
        Some(wv) => f(&wv).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// Reader mode on/off for a tab (reader.js runs inside the page).
#[tauri::command]
fn tab_reader(app: AppHandle, webview: Webview, id: u32) -> Result<(), String> {
    let ctx = ctx_of(&webview)?;
    let wv = app.get_webview(&ctx.tab_label(id)).ok_or("Tab nicht gefunden")?;
    wv.eval(include_str!("reader.js")).map_err(|e| e.to_string())
}

#[tauri::command]
fn tab_back(app: AppHandle, webview: Webview, id: u32) -> Result<(), String> {
    // own error page: skip WebView2's error entry below it too
    with_tab(&app, &webview, id, |wv| match neterror::current(wv.label()) {
        Some(s) if !s.game => wv.eval("history.go(-2)"),
        _ => wv.eval("history.back()"),
    })
}

#[tauri::command]
fn tab_forward(app: AppHandle, webview: Webview, id: u32) -> Result<(), String> {
    with_tab(&app, &webview, id, |wv| wv.eval("history.forward()"))
}

#[tauri::command]
fn tab_reload(app: AppHandle, webview: Webview, id: u32) -> Result<(), String> {
    // our own error / game page: reload what it stands for
    with_tab(&app, &webview, id, |wv| match neterror::current(wv.label()) {
        Some(s) if s.game => {
            let _ = neterror::show_game(wv);
            Ok(())
        }
        Some(s) => match Url::parse(&s.url) {
            Ok(u) => wv.navigate(u),
            Err(_) => wv.reload(),
        },
        None => wv.reload(),
    })
}

#[tauri::command]
fn tab_show(app: AppHandle, webview: Webview, id: u32) -> Result<(), String> {
    let ctx = ctx_of(&webview)?;
    set_desired(&app, &ctx.window, Desired::Only(Some(id)));
    show_only(&app, &ctx, Some(id));
    Ok(())
}

#[tauri::command]
fn tab_hide_all(app: AppHandle, webview: Webview) -> Result<(), String> {
    let ctx = ctx_of(&webview)?;
    set_desired(&app, &ctx.window, Desired::Only(None));
    show_only(&app, &ctx, None);
    Ok(())
}

#[tauri::command]
fn tab_close(app: AppHandle, webview: Webview, id: u32) -> Result<(), String> {
    let ctx = ctx_of(&webview)?;
    let tab = ctx.tab(id);
    blocker::forget_tab(&app, &tab);
    scriptguard::forget_tab(&app, &tab);
    private::forget_tab(&app, &tab);
    devtools::forget_tab(&app, &tab.label);
    siteinfo::forget_tab(&app, &tab);
    frame::forget(&app, &tab.label);
    with_tab(&app, &webview, id, |wv| wv.close())
}

#[tauri::command]
fn set_viewport(
    app: AppHandle,
    webview: Webview,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: Option<f64>,
) -> Result<(), String> {
    let ctx = ctx_of(&webview)?;
    let r = frame::radius(radius);
    app.state::<ViewportState>().0.lock().unwrap().entry(ctx.window.clone()).or_default().viewport =
        Viewport { x, y, w: width, h: height, r };
    for (label, wv) in app.webviews() {
        if ctx.tab_id(&label).is_some() {
            frame::place(&app, &wv, x, y, width, height, r);
        }
    }
    frame::enforce(&app, &ctx.window);
    Ok(())
}

/// Cut the open popovers (logical px rects + radius, window relative) out of
/// every tab view of the window, so they show above the live page.
#[tauri::command]
fn set_page_holes(app: AppHandle, webview: Webview, holes: Vec<[f64; 5]>) -> Result<(), String> {
    let ctx = ctx_of(&webview)?;
    let holes: Vec<[f64; 5]> = holes.into_iter().filter(|h| h.iter().all(|v| v.is_finite())).take(16).collect();
    for (label, wv) in app.webviews() {
        if ctx.tab_id(&label).is_some() {
            frame::set_holes(&wv, &holes);
        }
    }
    Ok(())
}

/// One tab webview rect (logical px) of a split layout.
#[derive(serde::Deserialize, Clone)]
struct PaneRect {
    id: u32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    /// Corner radius (logical px) of the pane body.
    #[serde(default)]
    radius: Option<f64>,
}

/// Show exactly the listed tab webviews at the given rects and hide all
/// others. An empty list hides every tab (the UI shows a placeholder).
#[tauri::command]
fn set_layout(app: AppHandle, webview: Webview, panes: Vec<PaneRect>) -> Result<(), String> {
    let ctx = ctx_of(&webview)?;
    apply_panes(&app, &ctx, &panes);
    set_desired(&app, &ctx.window, Desired::Panes(panes));
    Ok(())
}


// ---- Window controls as app commands (the custom titlebar lives in a child
// webview; going through our own commands avoids any JS-API/ACL ambiguity). ----
#[tauri::command]
fn win_minimize(webview: Webview) -> Result<(), String> {
    webview.window().minimize().map_err(|e| e.to_string())
}

#[tauri::command]
fn win_toggle_maximize(webview: Webview) -> Result<bool, String> {
    let w = webview.window();
    let maxed = w.is_maximized().map_err(|e| e.to_string())?;
    if maxed { w.unmaximize() } else { w.maximize() }.map_err(|e| e.to_string())?;
    Ok(!maxed)
}

#[tauri::command]
fn win_is_maximized(webview: Webview) -> Result<bool, String> {
    webview.window().is_maximized().map_err(|e| e.to_string())
}

#[tauri::command]
fn win_close(webview: Webview) -> Result<(), String> {
    webview.window().close().map_err(|e| e.to_string())
}

#[tauri::command]
fn win_start_drag(webview: Webview) -> Result<(), String> {
    webview.window().start_dragging().map_err(|e| e.to_string())
}

/// F12 / Ctrl+Shift+I: developer tools for the browser UI (debugging help).
#[tauri::command]
fn ui_devtools(webview: Webview) {
    if webview.is_devtools_open() { webview.close_devtools() } else { webview.open_devtools() }
}

fn commands() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        app_info,
        win_minimize,
        win_toggle_maximize,
        win_is_maximized,
        win_close,
        win_start_drag,
        ui_devtools,
        frame::win_set_fullscreen,
        tab_create,
        tab_navigate,
        tab_back,
        tab_forward,
        tab_reload,
        tab_show,
        tab_hide_all,
        snapshot::tab_snapshot,
        tab_close,
        perf::tab_sleep,
        perf::tab_wake,
        perf::tab_set_muted,
        perf::perf_set_limits,
        perf::perf_stats,
        set_viewport,
        set_page_holes,
        set_layout,
        private::private_open,
        private::private_status,
        private::private_set_doh,
        private::private_set_mode,
        private::private_set_proxy,
        private::private_net_test,
        private::private_tor_download,
        private::private_tor_start,
        private::private_tor_new_identity,
        private::private_cookie_decide,
        private::private_cookie_cancel,
        private::private_https_allow,
        private::private_https_back,
        ext::ext_list,
        ext::ext_pick,
        ext::ext_install_folder,
        ext::ext_install_crx,
        ext::ext_install_store,
        ext::ext_install_commit,
        ext::ext_install_cancel,
        ext::ext_set_enabled,
        ext::ext_remove,
        ext::ext_popup_open,
        ext::ext_popup_close,
        ai::ai_get_config,
        ai::ai_set_config,
        ai::ai_set_key,
        ai::ai_clear_key,
        ai::ai_chat,
        ai::ai_cancel,
        speech::speech_supported,
        speech::speech_start,
        speech::speech_stop,
        speech::speech_open_settings,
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
        vault::vault_dev_unlock,
        vault::vault_lock,
        vault::vault_change_password,
        vault::vault_pin_status,
        vault::vault_pin_set,
        vault::vault_setup_pin,
        vault::vault_pin_remove,
        vault::vault_unlock_pin,
        vault::bookmarks_list,
        vault::bookmark_add,
        vault::bookmark_remove,
        vault::bookmark_is,
        vault::bookmark_update,
        vault::bookmarks_reorder,
        browsing::settings_get,
        browsing::settings_set,
        browsing::settings_pick_folder,
        browsing::settings_default_download_dir,
        browsing::history_add,
        browsing::history_list,
        browsing::history_remove,
        browsing::browsing_clear,
        browsing::logins_list,
        pwfill::pw_offer_answer,
        browsing::login_save,
        browsing::login_remove,
        browsing::download_show,
        downloads::dl_list,
        downloads::dl_action,
        downloads::dl_clear,
        downloads::dl_open,
        downloads::tab_screenshot,
        tab_reader,
        import::import_detect,
        import::import_run,
        import::import_pick_file,
        import::import_csv,
        import::import_html,
        omni::omni_suggest,
        siteinfo::site_info,
        siteinfo::site_perm_set,
        siteinfo::site_reset,
        siteinfo::site_shield_get,
        siteinfo::site_shield_set,
        siteinfo::site_clear_data,
        siteinfo::permission_answer,
        diag::open_log_folder,
        ctxmenu::ctxmenu_show,
        ctxmenu::ctxmenu_place,
        ctxmenu::ctxmenu_pick,
        ctxmenu::ctxmenu_cancel,
        ctxmenu::ctx_copy_text,
        devtools::devtools_call,
        devtools::devtools_listen
    ]
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let handler = commands();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(ViewportState::default())
        .manage(CreateLock::default())
        .manage(frame::FrameState::default())
        .manage(vault::VaultState::default())
        .manage(pwfill::PwState::default())
        .manage(downloads::DlState::default())
        .manage(blocker::BlockerState::default())
        .manage(siteinfo::SiteState::default())
        .manage(scriptguard::GuardState::default())
        .manage(ai::AiState::default())
        .manage(private::PrivateState::default())
        .manage(private_net::NetState::default())
        .manage(tor::TorState::default())
        .manage(ctxmenu::CtxState::default())
        .manage(devtools::DevtoolsState::default())
        .invoke_handler(move |invoke| {
            // Sync commands run right here on the main thread; async ones are
            // only spawned here. Slow ones are logged (diagnostics).
            let cmd = invoke.message.command().to_string();
            diag::main_op(&cmd);
            let t = std::time::Instant::now();
            let r = handler(invoke);
            let ms = t.elapsed().as_millis();
            if ms > diag::SLOW_MS {
                diag::log(format!("command {cmd} blocked the main thread for {ms} ms"));
            }
            r
        })
        .on_window_event(|window, event| match event {
            // Encrypt the profile before the main window goes away.
            WindowEvent::CloseRequested { api, .. } => {
                if window.label() == "main" && vault::begin_exit(window.app_handle()) {
                    api.prevent_close();
                }
            }
            // A fullscreen video follows the window size; the own
            // right-click menu does not follow the window around (closes).
            WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                if matches!(event, WindowEvent::Resized(_)) {
                    frame::on_window_resized(window.app_handle(), window.label());
                }
                let (app, label) = (window.app_handle().clone(), window.label().to_string());
                let _ = window.app_handle().run_on_main_thread(move || ctxmenu::close_window_menu(&app, &label));
            }
            // Private window gone: forget its state, wipe its profile.
            WindowEvent::Destroyed => private::on_window_destroyed(window.app_handle(), window.label()),
            _ => {}
        })
        .setup(|app| {
            diag::init(app.handle());
            diag::log(format!(
                "PopBro {} start; data root {}; WebView2 {}",
                app.package_info().version,
                paths::data_root(app.handle()).display(),
                tauri::webview_version().unwrap_or_else(|e| format!("unknown ({e})"))
            ));
            diag::start_watchdog(app.handle());
            vault::init(app.handle());
            private::wipe_leftovers(app.handle());
            ext::init(app.handle());
            browsing::start_autolock(app.handle());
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
            backdrop::keep_glass(&window);

            let size = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);
            let ui = window.add_child(
                shared_env(WebviewBuilder::new("ui", WebviewUrl::App("index.html".into())), app.handle())
                    .transparent(true)
                    .auto_resize(),
                LogicalPosition::new(0.0, 0.0),
                size,
            )?;
            ctxmenu::install(app.handle(), &WinCtx::main(), None, &ui);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building PopBro")
        .run(|app, event| match event {
            RunEvent::ExitRequested { api, .. } => {
                if vault::begin_exit(app) {
                    api.prevent_exit();
                }
            }
            RunEvent::Exit => {
                tor::stop(app);
                private::wipe_all_now(app);
            }
            _ => {}
        });
}
