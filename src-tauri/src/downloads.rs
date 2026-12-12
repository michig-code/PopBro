//! Download manager: every tab's WebView2 `DownloadStarting` is handled here
//! (Edge's own download flyout stays hidden). Downloads go to the chosen folder
//! or, with "ask where to save", to a path from a Save dialog. Progress, pause,
//! resume and cancel reach the window's UI as `dl-update` events; the list lives
//! in memory for this session only (nothing about downloads is written to disk).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Manager, Webview};

use crate::winctx::WinCtx;

#[derive(Serialize, Clone, Debug)]
pub struct Dl {
    pub id: u64,
    #[serde(skip)]
    pub ui: String,
    pub name: String,
    pub path: String,
    pub url: String,
    pub mime: String,
    pub total: i64,
    pub received: i64,
    /// "progress" | "paused" | "done" | "failed" | "cancelled" | "asking"
    pub state: String,
    pub can_resume: bool,
    pub started: u64,
}

/// Ids for downloads and screenshots.
static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[derive(Default)]
pub struct DlState(pub Mutex<HashMap<u64, Dl>>);

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn pref_bool(app: &AppHandle, key: &str, dflt: bool) -> bool {
    crate::browsing::pref(app, key).and_then(|v| v.as_bool()).unwrap_or(dflt)
}

/// Store + send one download's state to its window.
fn publish(app: &AppHandle, dl: Dl, first: bool) {
    let ui = dl.ui.clone();
    app.state::<DlState>().0.lock().unwrap().insert(dl.id, dl.clone());
    let popup = first && pref_bool(app, "download_popup", true);
    crate::emit_ui(app, &ui, "dl-update", serde_json::json!({ "dl": dl, "popup": popup }));
}

fn update(app: &AppHandle, id: u64, f: impl FnOnce(&mut Dl)) {
    let dl = {
        let st = app.state::<DlState>();
        let mut map = st.0.lock().unwrap();
        let Some(d) = map.get_mut(&id) else { return };
        f(d);
        d.clone()
    };
    crate::emit_ui(app, &dl.ui.clone(), "dl-update", serde_json::json!({ "dl": dl, "popup": false }));
}

/// Hook downloads of one tab webview.
pub fn install(app: &AppHandle, ctx: &WinCtx, webview: &Webview) {
    #[cfg(windows)]
    {
        let (a, c) = (app.clone(), ctx.clone());
        if let Err(e) = webview.with_webview(move |w| {
            if let Err(e) = win::hook(&a, &c, &w) {
                crate::diag::log(format!("downloads: hook failed: {e}"));
            }
        }) {
            crate::diag::log(format!("downloads: with_webview failed: {e}"));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, ctx, webview);
    }
}

fn owned(app: &AppHandle, webview: &Webview, id: u64) -> Result<Dl, String> {
    let ctx = WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    let st = app.state::<DlState>();
    let map = st.0.lock().unwrap();
    map.get(&id).filter(|d| d.ui == ctx.ui).cloned().ok_or_else(|| "Download nicht gefunden".into())
}

/* ---------------------------------------------------------------- commands */

/// Downloads of the calling window (newest first).
#[tauri::command]
pub fn dl_list(app: AppHandle, webview: Webview) -> Result<Vec<Dl>, String> {
    let ctx = WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    let st = app.state::<DlState>();
    let map = st.0.lock().unwrap();
    let mut v: Vec<Dl> = map.values().filter(|d| d.ui == ctx.ui).cloned().collect();
    v.sort_by(|a, b| b.started.cmp(&a.started));
    Ok(v)
}

/// pause | resume | cancel | remove
#[tauri::command]
pub fn dl_action(app: AppHandle, webview: Webview, id: u64, action: String) -> Result<(), String> {
    let dl = owned(&app, &webview, id)?;
    match action.as_str() {
        "remove" => {
            if matches!(dl.state.as_str(), "progress" | "paused" | "asking") {
                return Err("Download läuft noch".into());
            }
            app.state::<DlState>().0.lock().unwrap().remove(&id);
            Ok(())
        }
        "pause" | "resume" | "cancel" => {
            #[cfg(windows)]
            let a = app.clone();
            #[cfg(windows)]
            return app.run_on_main_thread(move || win::op(&a, id, &action)).map_err(|e| e.to_string());
            #[cfg(not(windows))]
            return Err("nur unter Windows".into());
        }
        _ => Err("unbekannte Aktion".into()),
    }
}

/// Remove all finished downloads from the list (files stay).
#[tauri::command]
pub fn dl_clear(app: AppHandle, webview: Webview) -> Result<(), String> {
    let ctx = WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    app.state::<DlState>()
        .0
        .lock()
        .unwrap()
        .retain(|_, d| d.ui != ctx.ui || matches!(d.state.as_str(), "progress" | "paused" | "asking"));
    Ok(())
}

/// Open the finished file (`show`: select it in Explorer instead).
#[tauri::command]
pub fn dl_open(app: AppHandle, webview: Webview, id: u64, show: bool) -> Result<(), String> {
    let dl = owned(&app, &webview, id)?;
    let p = PathBuf::from(&dl.path);
    if !show && (dl.state != "done" || !p.is_file()) {
        return Err("Datei nicht gefunden".into());
    }
    #[cfg(windows)]
    return if !show {
        win::shell_open(&p)
    } else if p.exists() {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", p.display()))
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    } else {
        let dir = p.parent().ok_or("Ordner nicht gefunden")?;
        std::process::Command::new("explorer.exe").arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
    };
    #[cfg(not(windows))]
    {
        let target = if show { p.parent().map(std::path::Path::to_path_buf).unwrap_or_default() } else { p };
        std::process::Command::new("xdg-open").arg(target).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

/// Screenshot of the visible page as PNG into the download folder; it shows
/// up in the download list like a finished download.
#[tauri::command]
pub async fn tab_screenshot(app: AppHandle, webview: Webview, id: u32, host: String) -> Result<Dl, String> {
    let ctx = WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    let png = crate::snapshot::capture_png(&app, &ctx, id).await?;
    if png.is_empty() {
        return Err("Screenshot fehlgeschlagen".into());
    }
    let dir = crate::browsing::pref(&app, "download_dir")
        .and_then(|v| v.as_str().map(PathBuf::from))
        .filter(|p| p.is_dir())
        .or_else(|| app.path().download_dir().ok())
        .ok_or("Kein Download-Ordner")?;
    let safe: String = host.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')).take(60).collect();
    let stamp = now_ms() / 1000;
    let base = if safe.is_empty() { format!("Screenshot {stamp}.png") } else { format!("Screenshot {safe} {stamp}.png") };
    let target = crate::browsing::download_target_in(&dir, std::ffi::OsStr::new(&base));
    std::fs::write(&target, &png).map_err(|e| e.to_string())?;
    let id = next_id();
    let dl = Dl {
        id,
        ui: ctx.ui.clone(),
        name: target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        path: target.to_string_lossy().to_string(),
        url: String::new(),
        mime: "image/png".into(),
        total: png.len() as i64,
        received: png.len() as i64,
        state: "done".into(),
        can_resume: false,
        started: now_ms(),
    };
    publish(&app, dl.clone(), true);
    Ok(dl)
}

/* ---------------------------------------------------------------- WebView2 */

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use tauri::webview::PlatformWebview;
    use tauri::AppHandle;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{take_pwstr, BytesReceivedChangedEventHandler, DownloadStartingEventHandler, StateChangedEventHandler};
    use windows::core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR};

    use super::{now_ms, publish, update, Dl};
    use crate::winctx::WinCtx;

    thread_local! {
        // COM objects stay on the main (UI) thread.
        static OPS: RefCell<HashMap<u64, ICoreWebView2DownloadOperation>> = RefCell::new(HashMap::new());
        static ASKING: RefCell<HashMap<u64, (ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Deferral)>> = RefCell::new(HashMap::new());
        static LAST_EMIT: RefCell<HashMap<u64, u64>> = RefCell::new(HashMap::new());
    }

    fn s(f: impl FnOnce(&mut PWSTR) -> windows::core::Result<()>) -> String {
        let mut p = PWSTR::null();
        if f(&mut p).is_ok() {
            take_pwstr(p)
        } else {
            String::new()
        }
    }

    fn name_of(p: &str) -> String {
        Path::new(p).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
    }

    pub fn hook(app: &AppHandle, ctx: &WinCtx, w: &PlatformWebview) -> windows::core::Result<()> {
        unsafe {
            let core = w.controller().CoreWebView2()?;
            let (a, ui) = (app.clone(), ctx.ui.clone());
            let handler = DownloadStartingEventHandler::create(Box::new(move |_s, args| {
                crate::diag::main_op("DownloadStarting");
                let Some(args) = args else { return Ok(()) };
                args.SetHandled(true)?; // no Edge download flyout
                let op = args.DownloadOperation()?;
                let proposed = s(|p| args.ResultFilePath(p));
                let mut total = 0i64;
                let _ = op.TotalBytesToReceive(&mut total);
                let id = super::next_id();
                let target = crate::browsing::download_target(&a, Path::new(&proposed))
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or(proposed);
                let ask = super::pref_bool(&a, "download_ask", false);
                let dl = Dl {
                    id,
                    ui: ui.clone(),
                    name: name_of(&target),
                    path: target.clone(),
                    url: s(|p| op.Uri(p)),
                    mime: s(|p| op.MimeType(p)),
                    total,
                    received: 0,
                    state: if ask { "asking".into() } else { "progress".into() },
                    can_resume: false,
                    started: now_ms(),
                };
                watch(&a, id, &op)?;
                OPS.with(|o| o.borrow_mut().insert(id, op));
                if ask {
                    let deferral = args.GetDeferral()?;
                    ASKING.with(|m| m.borrow_mut().insert(id, (args.clone(), deferral)));
                    ask_path(&a, id, PathBuf::from(&target));
                } else {
                    args.SetResultFilePath(&HSTRING::from(target.as_str()))?;
                }
                publish(&a, dl, true);
                Ok(())
            }));
            let mut token = 0i64;
            core.cast::<ICoreWebView2_4>()?.add_DownloadStarting(&handler, &mut token)?;
        }
        Ok(())
    }

    /// Save dialog ("ask where to save each file"), then finish on the main thread.
    fn ask_path(app: &AppHandle, id: u64, proposed: PathBuf) {
        use tauri_plugin_dialog::DialogExt;
        let mut d = app.dialog().file();
        if let Some(dir) = proposed.parent() {
            d = d.set_directory(dir);
        }
        if let Some(n) = proposed.file_name() {
            d = d.set_file_name(n.to_string_lossy().to_string());
        }
        let a = app.clone();
        d.save_file(move |picked| {
            let path = picked.and_then(|p| p.into_path().ok());
            let a2 = a.clone();
            let _ = a.run_on_main_thread(move || finish_ask(&a2, id, path));
        });
    }

    fn finish_ask(app: &AppHandle, id: u64, path: Option<PathBuf>) {
        let Some((args, deferral)) = ASKING.with(|m| m.borrow_mut().remove(&id)) else { return };
        unsafe {
            match &path {
                Some(p) => {
                    let _ = args.SetResultFilePath(&HSTRING::from(p.as_os_str()));
                }
                None => {
                    let _ = args.SetCancel(true);
                }
            }
            let _ = deferral.Complete();
        }
        match path {
            Some(p) => update(app, id, |d| {
                d.name = name_of(&p.to_string_lossy());
                d.path = p.to_string_lossy().to_string();
                d.state = "progress".into();
            }),
            None => {
                OPS.with(|o| o.borrow_mut().remove(&id));
                use tauri::Manager;
                let ui = app.state::<super::DlState>().0.lock().unwrap().remove(&id).map(|d| d.ui);
                if let Some(ui) = ui {
                    crate::emit_ui(app, &ui, "dl-removed", serde_json::json!({ "id": id }));
                }
            }
        }
    }

    fn watch(app: &AppHandle, id: u64, op: &ICoreWebView2DownloadOperation) -> windows::core::Result<()> {
        unsafe {
            let a = app.clone();
            let bytes = BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
                let Some(op) = op else { return Ok(()) };
                // at most ~4 updates per second per download
                let now = now_ms();
                let due = LAST_EMIT.with(|l| {
                    let mut l = l.borrow_mut();
                    let last = l.entry(id).or_insert(0);
                    if now.saturating_sub(*last) >= 250 {
                        *last = now;
                        true
                    } else {
                        false
                    }
                });
                if due {
                    let (mut rec, mut tot) = (0i64, 0i64);
                    let _ = op.BytesReceived(&mut rec);
                    let _ = op.TotalBytesToReceive(&mut tot);
                    update(&a, id, |d| {
                        d.received = rec;
                        if tot > 0 {
                            d.total = tot;
                        }
                    });
                }
                Ok(())
            }));
            let mut t = 0i64;
            op.add_BytesReceivedChanged(&bytes, &mut t)?;

            let a = app.clone();
            let state = StateChangedEventHandler::create(Box::new(move |op, _| {
                let Some(op) = op else { return Ok(()) };
                let mut st = COREWEBVIEW2_DOWNLOAD_STATE::default();
                op.State(&mut st)?;
                let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                let _ = op.InterruptReason(&mut reason);
                let mut can = BOOL(0);
                let _ = op.CanResume(&mut can);
                let (mut rec, mut tot) = (0i64, 0i64);
                let _ = op.BytesReceived(&mut rec);
                let _ = op.TotalBytesToReceive(&mut tot);
                let path = s(|p| op.ResultFilePath(p));
                let state = if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                    "done"
                } else if st == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                    "progress"
                } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
                    "paused"
                } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                    "cancelled"
                } else {
                    "failed"
                };
                if matches!(state, "done" | "cancelled") || (state == "failed" && !can.as_bool()) {
                    OPS.with(|o| o.borrow_mut().remove(&id));
                    LAST_EMIT.with(|l| l.borrow_mut().remove(&id));
                }
                update(&a, id, |d| {
                    d.state = state.into();
                    d.received = rec;
                    if tot > 0 {
                        d.total = tot;
                    }
                    d.can_resume = can.as_bool();
                    if !path.is_empty() {
                        d.name = name_of(&path);
                        d.path = path.clone();
                    }
                });
                Ok(())
            }));
            let mut t = 0i64;
            op.add_StateChanged(&state, &mut t)?;
        }
        Ok(())
    }

    /// pause / resume / cancel (main thread).
    pub fn op(app: &AppHandle, id: u64, action: &str) {
        if action == "cancel" && ASKING.with(|m| m.borrow().contains_key(&id)) {
            finish_ask(app, id, None);
            return;
        }
        let Some(op) = OPS.with(|o| o.borrow().get(&id).cloned()) else { return };
        let r = unsafe {
            match action {
                "pause" => op.Pause(),
                "resume" => op.Resume(),
                _ => op.Cancel(),
            }
        };
        if let Err(e) = r {
            crate::diag::log(format!("downloads: {action} failed: {e}"));
        }
    }

    /// Open a file with its default program.
    pub fn shell_open(p: &Path) -> Result<(), String> {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let file = HSTRING::from(p.as_os_str());
        let r = unsafe { ShellExecuteW(None, &HSTRING::from("open"), &file, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        if r.0 as isize > 32 {
            Ok(())
        } else {
            Err("Datei konnte nicht geöffnet werden".into())
        }
    }
}
