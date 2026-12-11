//! Native page views inside PopBro's rounded glass frame, and fullscreen.
//!
//! * Corners: every page view (tab, private tab, AI web panel) is a WebView2
//!   hosted by wry in its own container child HWND — the HWND handed to
//!   `CreateCoreWebView2Controller`, which `ICoreWebView2Controller::ParentWindow`
//!   returns. A rounded window region on that container clips the browser
//!   content (child windows are clipped to their parent's region). The radius
//!   comes from the UI (CSS `--viewport-radius` / `--pane-radius`, read with
//!   getComputedStyle, so CSS stays the single source). A subclass on the
//!   container re-applies the region on every WM_SIZE, so any resize path
//!   (set_size, DPI change, …) keeps the corners.
//! * App fullscreen (F11 / menu): the window goes fullscreen and the UI hides
//!   its chrome (html.fullscreen); page views follow via set_viewport.
//! * Element fullscreen (a video's fullscreen button): WebView2 raises
//!   ContainsFullScreenElementChanged; the window goes fullscreen and the page
//!   view that owns it covers the whole window until it leaves fullscreen.
//! * F11 / Esc pressed while the keyboard focus is inside a page view never
//!   reaches the UI webview, so AcceleratorKeyPressed forwards them ("fs-key").

use std::collections::HashMap;
use std::sync::Mutex;

use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, Webview};

use crate::emit_ui;
use crate::winctx::WinCtx;

/// Largest corner radius (logical px) the UI may ask for.
const MAX_RADIUS: f64 = 64.0;

#[derive(Default, Clone)]
struct Fs {
    /// F11 / menu fullscreen is on.
    app: bool,
    /// Label of the page view whose element (video) is fullscreen.
    elem: Option<String>,
    /// The window was not fullscreen before the element went fullscreen.
    elem_restore: bool,
}

#[derive(Default)]
pub struct FrameState {
    /// Radius the UI wants per page view label (logical px).
    wanted: Mutex<HashMap<String, f64>>,
    /// Radius last applied to the native view.
    applied: Mutex<HashMap<String, f64>>,
    /// Fullscreen state per window label.
    fs: Mutex<HashMap<String, Fs>>,
}

fn st(app: &AppHandle) -> &FrameState {
    app.state::<FrameState>().inner()
}

/// Sanitised radius from the UI.
pub fn radius(r: Option<f64>) -> f64 {
    match r {
        Some(r) if r.is_finite() => r.clamp(0.0, MAX_RADIUS),
        _ => 0.0,
    }
}

/// UI webview of a window label ("main" → "ui", "private-n" → "pui-n").
fn ui_of(window: &str) -> Option<String> {
    if window == "main" {
        return Some("ui".into());
    }
    window.strip_prefix("private-")?.parse::<u32>().ok().map(|n| WinCtx::private(n).ui)
}

/// Page view that owns element fullscreen in `window`, if any.
pub fn elem_owner(app: &AppHandle, window: &str) -> Option<String> {
    st(app).fs.lock().unwrap().get(window).and_then(|f| f.elem.clone())
}

fn is_owner(app: &AppHandle, wv: &Webview) -> bool {
    elem_owner(app, wv.window().label()).as_deref() == Some(wv.label())
}

/// Apply a corner radius to the native view (no-op if unchanged).
fn apply_radius(app: &AppHandle, wv: &Webview, r: f64) {
    {
        let mut applied = st(app).applied.lock().unwrap();
        if applied.get(wv.label()) == Some(&r) {
            return;
        }
        applied.insert(wv.label().to_string(), r);
    }
    #[cfg(windows)]
    {
        let label = wv.label().to_string();
        if let Err(e) = wv.with_webview(move |w| {
            if let Err(e) = win::round(&w, r) {
                crate::diag::log(format!("rounded corners failed for {label}: {e}"));
            }
        }) {
            crate::diag::log(format!("rounded corners: with_webview failed: {e}"));
        }
    }
}

/// Remember (and apply, unless the view is in element fullscreen) the radius.
pub fn set_radius(app: &AppHandle, wv: &Webview, r: f64) {
    st(app).wanted.lock().unwrap().insert(wv.label().to_string(), r);
    if !is_owner(app, wv) {
        apply_radius(app, wv, r);
    }
}

/// Move / resize a page view (logical px, window relative) with rounded
/// corners. A view that owns element fullscreen keeps covering the window.
pub fn place(app: &AppHandle, wv: &Webview, x: f64, y: f64, w: f64, h: f64, r: f64) {
    st(app).wanted.lock().unwrap().insert(wv.label().to_string(), r);
    if is_owner(app, wv) {
        return;
    }
    let _ = wv.set_position(tauri::LogicalPosition::new(x, y));
    let _ = wv.set_size(tauri::LogicalSize::new(w.max(1.0), h.max(1.0)));
    apply_radius(app, wv, r);
}

/// Popover cut-outs (logical px, window relative, with corner radius) for a
/// page view: the UI shows through them, the page keeps running elsewhere.
pub fn set_holes(wv: &Webview, cut: &[[f64; 5]]) {
    #[cfg(windows)]
    {
        let Ok(scale) = wv.window().scale_factor() else { return };
        let Ok(pos) = wv.position() else { return };
        let local: Vec<[i32; 5]> = cut
            .iter()
            .map(|[x, y, w, h, r]| {
                [
                    (x * scale).round() as i32 - pos.x,
                    (y * scale).round() as i32 - pos.y,
                    (w * scale).round() as i32,
                    (h * scale).round() as i32,
                    (r * scale).round() as i32,
                ]
            })
            .collect();
        let label = wv.label().to_string();
        let _ = wv.with_webview(move |w| {
            if let Err(e) = win::set_holes(&w, local) {
                crate::diag::log(format!("page holes failed for {label}: {e}"));
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (wv, cut);
}

/// A page view is gone: forget its state (and end its element fullscreen).
pub fn forget(app: &AppHandle, label: &str) {
    st(app).wanted.lock().unwrap().remove(label);
    st(app).applied.lock().unwrap().remove(label);
    let owner_of = st(app)
        .fs
        .lock()
        .unwrap()
        .iter()
        .find(|(_, f)| f.elem.as_deref() == Some(label))
        .map(|(w, _)| w.clone());
    if let Some(window) = owner_of {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { leave_element(&app, &window, None) });
    }
}

/// While a view owns element fullscreen: it covers the whole window, every
/// other page view of the window stays hidden. Called after layout changes
/// and window resizes.
pub fn enforce(app: &AppHandle, window: &str) {
    let Some(owner) = elem_owner(app, window) else { return };
    let Some(win) = app.get_window(window) else { return };
    let size = win.inner_size().unwrap_or(PhysicalSize::new(1, 1));
    let ui = ui_of(window);
    for wv in win.webviews() {
        let label = wv.label();
        if Some(label) == ui.as_deref() {
            continue;
        }
        if label == owner {
            let _ = wv.set_position(PhysicalPosition::new(0, 0));
            let _ = wv.set_size(size);
            apply_radius(app, &wv, 0.0);
            let _ = wv.show();
        } else {
            let _ = wv.hide();
        }
    }
}

/// Window resized: a fullscreen element follows the new size.
pub fn on_window_resized(app: &AppHandle, window: &str) {
    if elem_owner(app, window).is_some() {
        enforce(app, window);
    }
}

fn emit_fs(app: &AppHandle, window: &str, label: &str, on: bool) {
    let Some(ui) = ui_of(window) else { return };
    let id = WinCtx::from_ui(&ui).and_then(|c| c.tab_id(label));
    emit_ui(app, &ui, "tab-fullscreen", serde_json::json!({ "id": id, "label": label, "on": on }));
}

/// ContainsFullScreenElementChanged of a page view. Runs off the WebView2
/// callback (tokio task): window ops from inside it could re-enter WebView2.
fn on_element_fullscreen(app: &AppHandle, label: &str, on: bool) {
    let Some(wv) = app.get_webview(label) else { return };
    let win = wv.window();
    let window = win.label().to_string();
    if on {
        let was = win.is_fullscreen().unwrap_or(false);
        {
            let mut fs = st(app).fs.lock().unwrap();
            let f = fs.entry(window.clone()).or_default();
            // Another view of this window was fullscreen: keep its restore flag.
            if f.elem.is_none() {
                f.elem_restore = !was;
            }
            f.elem = Some(label.to_string());
        }
        crate::diag::log(format!("element fullscreen on in {label}"));
        if !was {
            let _ = win.set_fullscreen(true);
        }
        enforce(app, &window);
        emit_fs(app, &window, label, true);
    } else {
        leave_element(app, &window, Some(label));
    }
}

/// End element fullscreen in `window` (if `label` is given, only if it owns it).
fn leave_element(app: &AppHandle, window: &str, label: Option<&str>) {
    let (owner, restore) = {
        let mut fs = st(app).fs.lock().unwrap();
        let Some(f) = fs.get_mut(window) else { return };
        match (&f.elem, label) {
            (None, _) => return,
            (Some(o), Some(l)) if o != l => return,
            _ => {}
        }
        let owner = f.elem.take().unwrap_or_default();
        (owner, f.elem_restore && !f.app)
    };
    crate::diag::log(format!("element fullscreen off in {owner}"));
    if let Some(win) = app.get_window(window) {
        if restore {
            let _ = win.set_fullscreen(false);
        }
    }
    if let Some(wv) = app.get_webview(&owner) {
        let r = st(app).wanted.lock().unwrap().get(&owner).copied().unwrap_or(0.0);
        apply_radius(app, &wv, r);
    }
    // Back to what the UI laid out (viewport / split panes, AI panel).
    crate::relayout(app, window);
    if window == "main" {
        crate::aiweb::reapply(app);
    }
    emit_fs(app, window, &owner, false);
}

/// F11 / menu: app fullscreen of the calling window.
#[tauri::command]
pub fn win_set_fullscreen(app: AppHandle, webview: Webview, on: bool) -> Result<bool, String> {
    WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    let win = webview.window();
    let elem = {
        let mut fs = st(&app).fs.lock().unwrap();
        let f = fs.entry(win.label().to_string()).or_default();
        f.app = on;
        if on {
            f.elem_restore = false;
        } else if f.elem.is_some() {
            // leave the window fullscreen until the video exits, then restore
            f.elem_restore = true;
        }
        f.elem.is_some()
    };
    if on || !elem {
        win.set_fullscreen(on).map_err(|e| e.to_string())?;
    }
    Ok(on)
}

/// F11 inside a page: a fullscreen element leaves fullscreen first.
fn exit_element(wv: &Webview) {
    let _ = wv.eval("document.fullscreenElement && document.exitFullscreen && document.exitFullscreen().catch(()=>{})");
}

fn on_key(app: &AppHandle, label: &str, key: &str) {
    let Some(wv) = app.get_webview(label) else { return };
    let window = wv.window().label().to_string();
    let (app_fs, owner) = {
        let fs = st(app).fs.lock().unwrap();
        let f = fs.get(&window).cloned().unwrap_or_default();
        (f.app, f.elem)
    };
    if owner.is_some() {
        if key == "F11" {
            if let Some(o) = owner.and_then(|o| app.get_webview(&o)) {
                exit_element(&o);
            }
        }
        return; // Esc in element fullscreen: WebView2 handles it itself
    }
    if key == "Escape" && !app_fs {
        return;
    }
    if let Some(ui) = ui_of(&window) {
        emit_ui(app, &ui, "fs-key", serde_json::json!({ "key": key }));
    }
}

/// Hook a freshly created page view (tab, private tab, AI panel).
pub fn install(app: &AppHandle, wv: &Webview, r: f64) {
    set_radius(app, wv, r);
    #[cfg(windows)]
    {
        let (app, label) = (app.clone(), wv.label().to_string());
        let res = wv.with_webview(move |w| {
            if let Err(e) = win::hook(&app, &label, &w) {
                crate::diag::log(format!("fullscreen hook failed for {label}: {e}"));
            }
        });
        if let Err(e) = res {
            crate::diag::log(format!("fullscreen hook: with_webview failed: {e}"));
        }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use tauri::webview::PlatformWebview;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_PHYSICAL_KEY_STATUS,
    };
    use webview2_com::{AcceleratorKeyPressedEventHandler, ContainsFullScreenElementChangedEventHandler};
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, WM_NCDESTROY, WM_SIZE};

    const SUBCLASS_ID: usize = 0x506F_4272; // "PoBr"
    const VK_ESCAPE: u32 = 0x1B;
    const VK_F11: u32 = 0x7A;

    /// Cut-outs per container HWND: [x, y, w, h, radius] in physical px,
    /// view relative. Popovers of the UI show through them while the page
    /// itself keeps running (videos play on) instead of being hidden.
    fn holes() -> &'static Mutex<HashMap<isize, Vec<[i32; 5]>>> {
        static H: std::sync::OnceLock<Mutex<HashMap<isize, Vec<[i32; 5]>>>> = std::sync::OnceLock::new();
        H.get_or_init(Default::default)
    }

    /// Region on the container HWND; `r100` = logical radius × 100.
    unsafe fn set_region(hwnd: HWND, w: i32, h: i32, r100: usize) {
        let cut = holes().lock().unwrap().get(&(hwnd.0 as isize)).cloned().unwrap_or_default();
        if (r100 == 0 && cut.is_empty()) || w <= 0 || h <= 0 {
            let _ = SetWindowRgn(hwnd, None, true);
            return;
        }
        let dpi = match GetDpiForWindow(hwnd) {
            0 => 96,
            d => d,
        };
        let d = ((r100 as f64 / 100.0) * dpi as f64 / 96.0 * 2.0).round() as i32;
        // +1: the right / bottom edges of a region are exclusive.
        let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, d, d);
        if !rgn.is_invalid() {
            for [x, y, hw, hh, r] in cut {
                let hole = CreateRoundRectRgn(x, y, x + hw + 1, y + hh + 1, 2 * r, 2 * r);
                if !hole.is_invalid() {
                    CombineRgn(Some(rgn), Some(rgn), Some(hole), RGN_DIFF);
                    let _ = DeleteObject(hole.into());
                }
            }
            // the system owns the region from here on (no DeleteObject)
            let _ = SetWindowRgn(hwnd, Some(rgn), true);
        }
    }

    /// Set the cut-outs of a page view and re-apply its region (main thread).
    pub fn set_holes(w: &PlatformWebview, cut: Vec<[i32; 5]>) -> windows::core::Result<()> {
        unsafe {
            let mut hwnd = HWND::default();
            w.controller().ParentWindow(&mut hwnd)?;
            if hwnd.is_invalid() {
                return Ok(());
            }
            let key = hwnd.0 as isize;
            {
                let mut m = holes().lock().unwrap();
                if m.get(&key).map_or(cut.is_empty(), |c| *c == cut) {
                    return Ok(());
                }
                if cut.is_empty() { m.remove(&key); } else { m.insert(key, cut); }
            }
            let r100 = radii().lock().unwrap().get(&key).copied().unwrap_or(0);
            let mut rc = RECT::default();
            GetClientRect(hwnd, &mut rc)?;
            set_region(hwnd, rc.right - rc.left, rc.bottom - rc.top, r100);
        }
        Ok(())
    }

    fn radii() -> &'static Mutex<HashMap<isize, usize>> {
        static R: std::sync::OnceLock<Mutex<HashMap<isize, usize>>> = std::sync::OnceLock::new();
        R.get_or_init(Default::default)
    }

    unsafe extern "system" fn subclass(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        r100: usize,
    ) -> LRESULT {
        match msg {
            WM_SIZE => {
                let w = (lparam.0 & 0xFFFF) as i32;
                let h = ((lparam.0 >> 16) & 0xFFFF) as i32;
                set_region(hwnd, w, h, r100);
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID);
                holes().lock().unwrap().remove(&(hwnd.0 as isize));
                radii().lock().unwrap().remove(&(hwnd.0 as isize));
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    /// Round the corners of the view's container window (main thread).
    pub fn round(w: &PlatformWebview, r: f64) -> windows::core::Result<()> {
        unsafe {
            let mut hwnd = HWND::default();
            w.controller().ParentWindow(&mut hwnd)?;
            if hwnd.is_invalid() {
                return Ok(());
            }
            let r100 = (r * 100.0).round().max(0.0) as usize;
            // Same proc + id again only updates the radius (dwRefData).
            let _ = SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, r100);
            radii().lock().unwrap().insert(hwnd.0 as isize, r100);
            let mut rc = RECT::default();
            GetClientRect(hwnd, &mut rc)?;
            set_region(hwnd, rc.right - rc.left, rc.bottom - rc.top, r100);
        }
        Ok(())
    }

    pub fn hook(app: &AppHandle, label: &str, w: &PlatformWebview) -> windows::core::Result<()> {
        unsafe {
            let controller = w.controller();
            let core = controller.CoreWebView2()?;

            let (a, l) = (app.clone(), label.to_string());
            let handler = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
                let Some(sender) = sender else { return Ok(()) };
                let mut on = BOOL(0);
                sender.ContainsFullScreenElement(&mut on)?;
                let (a, l, on) = (a.clone(), l.clone(), on.as_bool());
                tauri::async_runtime::spawn(async move { on_element_fullscreen(&a, &l, on) });
                Ok(())
            }));
            let mut token = 0i64;
            core.add_ContainsFullScreenElementChanged(&handler, &mut token)?;

            let (a, l) = (app.clone(), label.to_string());
            let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND(0);
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                    return Ok(());
                }
                let mut vk = 0u32;
                args.VirtualKey(&mut vk)?;
                let key = match vk {
                    VK_F11 => "F11",
                    VK_ESCAPE => "Escape",
                    _ => return Ok(()),
                };
                let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                let _ = args.PhysicalKeyStatus(&mut status);
                if key == "F11" {
                    args.SetHandled(true)?;
                }
                if status.WasKeyDown.as_bool() {
                    return Ok(()); // auto-repeat
                }
                let (a, l) = (a.clone(), l.clone());
                tauri::async_runtime::spawn(async move { on_key(&a, &l, key) });
                Ok(())
            }));
            let mut token = 0i64;
            controller.add_AcceleratorKeyPressed(&handler, &mut token)?;
        }
        Ok(())
    }
}
