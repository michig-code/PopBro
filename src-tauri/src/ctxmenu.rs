//! PopBro's own right-click menu (instead of the Edge/WebView2 one).
//!
//! WebView2's `ContextMenuRequested` is taken over in every tab webview (and
//! in the UI webview, for its text fields): the event is marked handled, its
//! args + a deferral are parked here, and the UI gets the target + the native
//! items. The UI builds the PopBro menu and shows it in a small overlay
//! webview (`ctxm-<window>`) that sits above the native tab views, so the page
//! never has to be hidden for it. A picked native command (copy, paste, save
//! image …) is handed back to WebView2 via `SelectedCommandId`, so it behaves
//! exactly like the built-in one; PopBro actions go to the UI.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;
use tauri::webview::WebviewBuilder;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl};

use crate::winctx::WinCtx;

const OVERLAY_PREFIX: &str = "ctxm-";
const MARGIN: f64 = 6.0;

fn overlay_label(window: &str) -> String {
    format!("{OVERLAY_PREFIX}{window}")
}

/// Window label of an overlay webview label ("ctxm-main" -> "main").
fn overlay_window(label: &str) -> Option<&str> {
    label.strip_prefix(OVERLAY_PREFIX)
}

/// Open menu per window: anchor (logical px in the window) + native request.
#[derive(Default)]
pub struct CtxState(Mutex<HashMap<String, OpenMenu>>);

#[derive(Clone)]
struct OpenMenu {
    x: f64,
    y: f64,
    req: Option<u64>,
    shown: bool,
}

#[derive(Serialize, Clone, Default)]
pub struct Target {
    pub kind: String,
    pub editable: bool,
    pub main_frame: bool,
    pub page: String,
    pub frame: String,
    pub link: Option<String>,
    pub link_text: Option<String>,
    pub src: Option<String>,
    pub selection: Option<String>,
}

#[derive(Serialize, Clone, Default)]
pub struct Item {
    pub id: i32,
    pub name: String,
    pub label: String,
    pub kind: String,
    pub enabled: bool,
    pub checked: bool,
    pub shortcut: String,
    pub children: Vec<Item>,
}

/// Hooks the context menu (and for tabs: DevTools keys, focus) of a webview.
/// `tab`: Some(id) for tab webviews, None for the window's UI webview.
pub fn install(app: &AppHandle, ctx: &WinCtx, tab: Option<u32>, webview: &Webview) {
    #[cfg(windows)]
    {
        let (a, c) = (app.clone(), ctx.clone());
        if let Err(e) = webview.with_webview(move |w| {
            if let Err(e) = win::hook(&a, &c, tab, &w) {
                crate::diag::log(format!("ctxmenu: hook failed: {e}"));
            }
        }) {
            crate::diag::log(format!("ctxmenu: with_webview failed: {e}"));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, ctx, tab, webview);
    }
}

/// Close the open menu of a window (if any) and give the request back.
pub fn close_window_menu(app: &AppHandle, window: &str) {
    let open = app.state::<CtxState>().0.lock().unwrap().remove(window);
    if let Some(open) = open {
        if let Some(ov) = app.get_webview(&overlay_label(window)) {
            let _ = ov.hide();
        }
        if let Some(req) = open.req {
            finish(app, req, None);
        }
    }
}

/// Complete a parked native request: run `command` (WebView2 command id) or nothing.
fn finish(app: &AppHandle, req: u64, command: Option<i32>) {
    #[cfg(windows)]
    {
        let _ = app.run_on_main_thread(move || win::complete(req, command));
    }
    #[cfg(not(windows))]
    {
        let _ = (app, req, command);
    }
}

/// UI: show the menu `model` at (x, y) (logical px in the window).
/// `req`: the native request it answers (None for UI-only menus, e.g. tabs).
#[tauri::command]
pub async fn ctxmenu_show(
    app: AppHandle,
    webview: Webview,
    req: Option<u64>,
    x: f64,
    y: f64,
    model: serde_json::Value,
) -> Result<(), String> {
    let ctx = WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    // An older menu of this window is answered first (nothing picked).
    let old = app.state::<CtxState>().0.lock().unwrap().insert(
        ctx.window.clone(),
        OpenMenu { x, y, req, shown: false },
    );
    if let Some(OpenMenu { req: Some(r), .. }) = old {
        if Some(r) != req {
            finish(&app, r, None);
        }
    }
    let label = overlay_label(&ctx.window);
    let ov = match app.get_webview(&label) {
        Some(ov) => ov,
        None => {
            let _one = crate::create_lock(&app).await;
            match app.get_webview(&label) {
                Some(ov) => ov,
                None => create_overlay(&app, &ctx)?,
            }
        }
    };
    use tauri::Emitter;
    ov.emit_to(tauri::EventTarget::webview(&label), "ctxm-model", model)
        .map_err(|e| e.to_string())
}

/// Created off the main thread (async command), like every other webview.
fn create_overlay(app: &AppHandle, ctx: &WinCtx) -> Result<Webview, String> {
    let window = app.get_window(&ctx.window).ok_or("window missing")?;
    let url = if ctx.private.is_some() { "ctxmenu.html?private=1" } else { "ctxmenu.html" };
    // Same data dir + options as the UI webview: same WebView2 environment.
    let builder = crate::shared_env(WebviewBuilder::new(overlay_label(&ctx.window), WebviewUrl::App(url.into())), app)
        .transparent(true)
        .focused(false);
    let ov = window
        .add_child(builder, LogicalPosition::new(-2000.0, -2000.0), LogicalSize::new(10.0, 10.0))
        .map_err(|e| e.to_string())?;
    let _ = ov.hide();
    crate::diag::log(format!("ctxmenu overlay created for {}", ctx.window));
    Ok(ov)
}

/// Overlay: the rendered menu is `width` x `height`; place it and show it.
#[tauri::command]
pub fn ctxmenu_place(app: AppHandle, webview: Webview, width: f64, height: f64) -> Result<(), String> {
    let window = overlay_window(webview.label()).ok_or("not allowed from this webview")?.to_string();
    let anchor = {
        let state = app.state::<CtxState>();
        let mut st = state.0.lock().unwrap();
        let Some(m) = st.get_mut(&window) else { return Ok(()) };
        m.shown = true;
        m.clone()
    };
    let win = webview.window();
    let scale = win.scale_factor().map_err(|e| e.to_string())?;
    let size = win.inner_size().map_err(|e| e.to_string())?.to_logical::<f64>(scale);
    let (w, h) = (width.ceil().max(40.0), height.ceil().max(20.0));
    let max_h = (size.height - 2.0 * MARGIN).max(40.0);
    let h = h.min(max_h);
    let mut x = anchor.x + 2.0;
    let mut y = anchor.y + 2.0;
    if x + w > size.width - MARGIN {
        x = (anchor.x - w - 2.0).max(MARGIN);
    }
    if y + h > size.height - MARGIN {
        y = (anchor.y - h - 2.0).max(MARGIN).min(size.height - MARGIN - h);
    }
    webview.set_position(LogicalPosition::new(x, y)).map_err(|e| e.to_string())?;
    webview.set_size(LogicalSize::new(w, h)).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        let (pw, ph, r) = ((w * scale).round() as i32, (h * scale).round() as i32, (14.0 * scale).round() as i32);
        let _ = webview.with_webview(move |pv| win::raise_and_round(&pv, pw, ph, r));
    }
    webview.show().map_err(|e| e.to_string())?;
    let _ = webview.set_focus();
    Ok(())
}

/// Overlay: the user picked something (or dismissed the menu: all None).
/// `command`: a native WebView2 command id; `action`: a PopBro action for the UI.
#[tauri::command]
pub fn ctxmenu_pick(
    app: AppHandle,
    webview: Webview,
    command: Option<i32>,
    action: Option<serde_json::Value>,
) -> Result<(), String> {
    let window = overlay_window(webview.label()).ok_or("not allowed from this webview")?.to_string();
    let _ = webview.hide();
    let open = app.state::<CtxState>().0.lock().unwrap().remove(&window);
    if let Some(req) = open.as_ref().and_then(|o| o.req) {
        finish(&app, req, command);
    }
    let ui = if window == "main" {
        "ui".to_string()
    } else {
        window.strip_prefix("private-").map(|n| format!("pui-{n}")).unwrap_or_default()
    };
    crate::emit_ui(&app, &ui, "ctx-closed", serde_json::json!({ "action": action }));
    Ok(())
}

/// UI: a native request it decided not to answer with a menu.
#[tauri::command]
pub fn ctxmenu_cancel(app: AppHandle, webview: Webview, req: Option<u64>) -> Result<(), String> {
    let ctx = WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    match req {
        Some(r) => {
            let mine = {
                let state = app.state::<CtxState>();
                let st = state.0.lock().unwrap();
                st.get(&ctx.window).map(|o| o.req == Some(r)).unwrap_or(false)
            };
            if mine {
                close_window_menu(&app, &ctx.window);
            } else {
                finish(&app, r, None);
            }
        }
        None => close_window_menu(&app, &ctx.window),
    }
    Ok(())
}

/// UI: put plain text on the clipboard (copy link / page address …). Done
/// natively: after the menu closes the UI webview may not have the focus
/// navigator.clipboard needs.
#[tauri::command]
pub fn ctx_copy_text(webview: Webview, text: String) -> Result<(), String> {
    WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    #[cfg(windows)]
    {
        win::set_clipboard(&text).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        Err("clipboard not available".into())
    }
}

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU64, Ordering};

    use tauri::webview::PlatformWebview;
    use tauri::AppHandle;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{
        take_pwstr, AcceleratorKeyPressedEventHandler, ContextMenuRequestedEventHandler, FocusChangedEventHandler,
    };
    use tauri::Manager;
    use windows::core::{Interface, BOOL, PWSTR};
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_F12, VK_MENU, VK_SHIFT};
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    };

    use super::{Item, Target};
    use crate::winctx::WinCtx;

    type Parked = (ICoreWebView2ContextMenuRequestedEventArgs, ICoreWebView2Deferral);

    thread_local! {
        // COM objects stay on the main (UI) thread they were created on.
        static PENDING: RefCell<HashMap<u64, Parked>> = RefCell::new(HashMap::new());
    }
    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn s(f: impl FnOnce(&mut PWSTR) -> windows::core::Result<()>) -> String {
        let mut p = PWSTR::null();
        if f(&mut p).is_ok() && !p.is_null() {
            take_pwstr(p)
        } else {
            String::new()
        }
    }

    fn b(f: impl FnOnce(&mut BOOL) -> windows::core::Result<()>) -> bool {
        let mut v = BOOL(0);
        f(&mut v).is_ok() && v.as_bool()
    }

    fn opt(has: bool, v: String) -> Option<String> {
        (has && !v.is_empty()).then_some(v)
    }

    unsafe fn items(list: &ICoreWebView2ContextMenuItemCollection, depth: u32) -> Vec<Item> {
        let mut out = Vec::new();
        let mut n = 0u32;
        if list.Count(&mut n).is_err() {
            return out;
        }
        for i in 0..n {
            let Ok(it) = list.GetValueAtIndex(i) else { continue };
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND;
            let _ = it.Kind(&mut kind);
            let mut id = 0i32;
            let _ = it.CommandId(&mut id);
            let kind_s = match kind {
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR => "separator",
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU => "submenu",
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_CHECK_BOX => "checkbox",
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_RADIO => "radio",
                _ => "command",
            };
            let children = if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU && depth < 3 {
                it.Children().map(|c| items(&c, depth + 1)).unwrap_or_default()
            } else {
                Vec::new()
            };
            out.push(Item {
                id,
                name: s(|p| it.Name(p)),
                label: s(|p| it.Label(p)),
                kind: kind_s.into(),
                enabled: b(|v| it.IsEnabled(v)),
                checked: b(|v| it.IsChecked(v)),
                shortcut: s(|p| it.ShortcutKeyDescription(p)),
                children,
            });
        }
        out
    }

    unsafe fn target(t: &ICoreWebView2ContextMenuTarget) -> Target {
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE;
        let _ = t.Kind(&mut kind);
        Target {
            kind: match kind {
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE => "image",
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT => "selection",
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO => "audio",
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO => "video",
                _ => "page",
            }
            .into(),
            editable: b(|v| t.IsEditable(v)),
            main_frame: b(|v| t.IsRequestedForMainFrame(v)),
            page: s(|p| t.PageUri(p)),
            frame: s(|p| t.FrameUri(p)),
            link: opt(b(|v| t.HasLinkUri(v)), s(|p| t.LinkUri(p))),
            link_text: opt(b(|v| t.HasLinkText(v)), s(|p| t.LinkText(p))),
            src: opt(b(|v| t.HasSourceUri(v)), s(|p| t.SourceUri(p))),
            selection: opt(b(|v| t.HasSelection(v)), s(|p| t.SelectionText(p))),
        }
    }

    fn key_down(vk: u16) -> bool {
        unsafe { (GetKeyState(vk as i32) as u16 & 0x8000) != 0 }
    }

    pub fn hook(app: &AppHandle, ctx: &WinCtx, tab: Option<u32>, w: &PlatformWebview) -> windows::core::Result<()> {
        unsafe {
            let controller = w.controller();
            let core = controller.CoreWebView2()?;
            let ui = ctx.ui.clone();

            // Context menu.
            let (a, u) = (app.clone(), ui.clone());
            let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_sender, args| {
                crate::diag::main_op("ContextMenuRequested");
                let Some(args) = args else { return Ok(()) };
                let list = args.MenuItems().map(|l| items(&l, 0)).unwrap_or_default();
                let tgt = args.ContextMenuTarget().map(|t| target(&t)).unwrap_or_default();
                let mut pt = POINT::default();
                let _ = args.Location(&mut pt);
                let deferral = args.GetDeferral()?;
                args.SetHandled(true)?;
                let req = NEXT.fetch_add(1, Ordering::Relaxed);
                PENDING.with(|p| p.borrow_mut().insert(req, (args.clone(), deferral)));
                crate::emit_ui(
                    &a,
                    &u,
                    "ctx-menu",
                    serde_json::json!({
                        "req": req, "tab": tab, "x": pt.x, "y": pt.y,
                        "target": tgt, "items": list,
                    }),
                );
                Ok(())
            }));
            let mut token = 0i64;
            core.cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(&handler, &mut token)?;

            // A click anywhere else (focus moves into a page or the UI) closes the menu.
            let (a, win) = (app.clone(), ctx.window.clone());
            let focus = FocusChangedEventHandler::create(Box::new(move |_, _| {
                let open = a.state::<super::CtxState>().0.lock().unwrap().get(&win).map(|o| o.shown).unwrap_or(false);
                if open {
                    let (a2, w2) = (a.clone(), win.clone());
                    let _ = a.run_on_main_thread(move || super::close_window_menu(&a2, &w2));
                }
                Ok(())
            }));
            let mut token = 0i64;
            controller.add_GotFocus(&focus, &mut token)?;

            let Some(id) = tab else { return Ok(()) };
            // Tabs: no Edge DevTools (F12 / Ctrl+Shift+I would open them). The
            // DevTools protocol PopBro's own DevTools use keeps working.
            core.Settings()?.SetAreDevToolsEnabled(false)?;
            let (a, u) = (app.clone(), ui);
            let keys = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                    return Ok(());
                }
                let mut vk = 0u32;
                args.VirtualKey(&mut vk)?;
                let ctrl_shift = key_down(VK_CONTROL.0) && key_down(VK_SHIFT.0) && !key_down(VK_MENU.0);
                let panel = match vk {
                    v if v == VK_F12.0 as u32 => Some("toggle"),
                    0x49 if ctrl_shift => Some("toggle"),   // I
                    0x4A if ctrl_shift => Some("console"),  // J
                    0x43 if ctrl_shift => Some("inspect"),  // C
                    _ => None,
                };
                // Ctrl+J (downloads) / Ctrl+Shift+S (screenshot) inside a page
                let ctrl_only = key_down(VK_CONTROL.0) && !key_down(VK_SHIFT.0) && !key_down(VK_MENU.0);
                let dl = match vk {
                    0x4A if ctrl_only => Some("toggle"),
                    0x53 if ctrl_shift => Some("shot"),
                    0x78 if !key_down(VK_CONTROL.0) && !key_down(VK_SHIFT.0) && !key_down(VK_MENU.0) => Some("reader"), // F9
                    _ => None,
                };
                // other browser shortcuts (new/close tab, address bar, private
                // window, lock …) also work while a page has the focus
                let shortcut = match vk {
                    0x54 | 0x57 | 0x4C if ctrl_only => Some(format!("ctrl-{}", (vk as u8 as char).to_ascii_lowercase())),
                    0x54 | 0x4E | 0x4C | 0x4F if ctrl_shift => Some(format!("ctrl-shift-{}", (vk as u8 as char).to_ascii_lowercase())),
                    _ => None,
                };
                if let Some(kind) = shortcut {
                    args.SetHandled(true)?;
                    crate::emit_ui(&a, &u, "dl-key", serde_json::json!({ "kind": kind }));
                    return Ok(());
                }
                if let Some(kind) = dl {
                    args.SetHandled(true)?;
                    crate::emit_ui(&a, &u, "dl-key", serde_json::json!({ "kind": kind }));
                    return Ok(());
                }
                if let Some(panel) = panel {
                    args.SetHandled(true)?;
                    crate::emit_ui(&a, &u, "devtools-key", serde_json::json!({ "id": id, "panel": panel }));
                }
                Ok(())
            }));
            let mut token = 0i64;
            controller.add_AcceleratorKeyPressed(&keys, &mut token)?;
        }
        Ok(())
    }

    /// Main thread only.
    pub fn complete(req: u64, command: Option<i32>) {
        let Some((args, deferral)) = PENDING.with(|p| p.borrow_mut().remove(&req)) else { return };
        unsafe {
            if let Some(c) = command {
                if let Err(e) = args.SetSelectedCommandId(c) {
                    crate::diag::log(format!("ctxmenu: command {c} failed: {e}"));
                }
            }
            let _ = deferral.Complete();
        }
    }

    pub fn set_clipboard(text: &str) -> windows::core::Result<()> {
        use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
        use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
        use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        use windows::Win32::System::Ole::CF_UNICODETEXT;
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let mem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
            let dst = GlobalLock(mem) as *mut u16;
            if dst.is_null() {
                let _ = GlobalFree(Some(mem));
                return Err(windows::core::Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
            let _ = GlobalUnlock(mem);
            let mut tries = 0;
            while OpenClipboard(None).is_err() {
                tries += 1;
                if tries > 10 {
                    let _ = GlobalFree(Some(mem));
                    return Err(windows::core::Error::from_thread());
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let res = EmptyClipboard().and_then(|_| SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(mem.0))));
            if res.is_err() {
                let _ = GlobalFree(Some(mem)); // not owned by the clipboard then
            }
            let _ = CloseClipboard();
            res.map(|_| ())
        }
    }

    /// Overlay above every tab view, with round corners (no see-through needed).
    pub fn raise_and_round(pv: &PlatformWebview, w: i32, h: i32, r: i32) {
        unsafe {
            let mut hwnd = HWND::default();
            if pv.controller().ParentWindow(&mut hwnd).is_err() || hwnd.is_invalid() {
                return;
            }
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
            );
            let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, r * 2, r * 2);
            // The window owns the region afterwards.
            let _ = SetWindowRgn(hwnd, Some(rgn), true);
        }
    }
}
