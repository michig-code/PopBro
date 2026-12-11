//! Tracker / ad blocker. Windows: hooks WebView2's WebResourceRequested on each
//! tab webview. Matching lives in blocker_rules.rs (pure, unit-tested).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, EventTarget, Manager, Webview};

use crate::blocker_rules::Rules;

const SETTING_KEY: &str = "tracker_protection";
const EMIT_INTERVAL: Duration = Duration::from_millis(200);
const RECENT_KEEP: usize = 8;

#[derive(Default)]
struct TabStat {
    count: u32,
    recent: VecDeque<String>,
    last_emit: Option<Instant>,
    dirty: bool,
}

pub struct BlockerState {
    enabled: AtomicBool,
    loaded: AtomicBool,
    total: AtomicU64,
    tabs: Mutex<HashMap<u32, TabStat>>,
    rules: Rules,
}

impl Default for BlockerState {
    fn default() -> Self {
        BlockerState {
            enabled: AtomicBool::new(true),
            loaded: AtomicBool::new(false),
            total: AtomicU64::new(0),
            tabs: Mutex::new(HashMap::new()),
            rules: Rules::builtin(),
        }
    }
}

#[derive(Serialize, Clone)]
struct TabBlocked {
    id: u32,
    count: u32,
    last_host: String,
    recent: Vec<String>,
}

#[derive(Serialize)]
pub struct BlockerStatus {
    enabled: bool,
    total_blocked: u64,
}

fn emit(app: &AppHandle, id: u32, count: u32, last_host: String, recent: Vec<String>) {
    let _ = app.emit_to(
        EventTarget::webview("ui"),
        "tab-blocked",
        TabBlocked { id, count, last_host, recent },
    );
}

/// Load the persisted flag once (needs the unlocked vault).
fn ensure_loaded(app: &AppHandle) {
    let st = app.state::<BlockerState>();
    if st.loaded.load(Ordering::Relaxed) {
        return;
    }
    if let Some(v) = crate::vault::setting_bool(app, SETTING_KEY) {
        st.enabled.store(v, Ordering::Relaxed);
        st.loaded.store(true, Ordering::Relaxed);
    }
}

/// Main-frame navigation started: reset this tab's counter.
pub fn reset_tab(app: &AppHandle, id: u32) {
    let st = app.state::<BlockerState>();
    st.tabs.lock().unwrap().insert(id, TabStat::default());
    emit(app, id, 0, String::new(), Vec::new());
}

pub fn forget_tab(app: &AppHandle, id: u32) {
    app.state::<BlockerState>().tabs.lock().unwrap().remove(&id);
}

/// Record one blocked request; emits to the UI at most ~5/s per tab.
fn record(app: &AppHandle, id: u32, host: String) {
    let st = app.state::<BlockerState>();
    st.total.fetch_add(1, Ordering::Relaxed);
    let payload = {
        let mut tabs = st.tabs.lock().unwrap();
        let t = tabs.entry(id).or_default();
        t.count += 1;
        if t.recent.front() != Some(&host) {
            t.recent.push_front(host.clone());
            t.recent.truncate(RECENT_KEEP);
        }
        let due = t.last_emit.is_none_or(|l| l.elapsed() >= EMIT_INTERVAL);
        if due {
            t.last_emit = Some(Instant::now());
            t.dirty = false;
            Some((t.count, t.recent.iter().cloned().collect::<Vec<_>>()))
        } else {
            t.dirty = true;
            None
        }
    };
    match payload {
        Some((count, recent)) => emit(app, id, count, host, recent),
        None => schedule_flush(app, id),
    }
}

/// Throttled-away updates must still arrive: flush the final count shortly after.
fn schedule_flush(app: &AppHandle, id: u32) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(EMIT_INTERVAL);
        let st = app.state::<BlockerState>();
        let payload = {
            let mut tabs = st.tabs.lock().unwrap();
            match tabs.get_mut(&id) {
                Some(t) if t.dirty => {
                    t.dirty = false;
                    t.last_emit = Some(Instant::now());
                    let recent: Vec<String> = t.recent.iter().cloned().collect();
                    Some((t.count, recent))
                }
                _ => None,
            }
        };
        if let Some((count, recent)) = payload {
            let last = recent.first().cloned().unwrap_or_default();
            emit(&app, id, count, last, recent);
        }
    });
}

#[tauri::command]
pub fn blocker_set_enabled(app: AppHandle, enabled: bool) -> Result<(), String> {
    let st = app.state::<BlockerState>();
    st.enabled.store(enabled, Ordering::Relaxed);
    st.loaded.store(true, Ordering::Relaxed);
    crate::vault::set_setting_bool(&app, SETTING_KEY, enabled)
}

#[tauri::command]
pub fn blocker_status(app: AppHandle) -> BlockerStatus {
    ensure_loaded(&app);
    let st = app.state::<BlockerState>();
    BlockerStatus {
        enabled: st.enabled.load(Ordering::Relaxed),
        total_blocked: st.total.load(Ordering::Relaxed),
    }
}

/// Install the request filter on a freshly created tab webview.
pub fn install(app: &AppHandle, id: u32, webview: &Webview) {
    ensure_loaded(app);
    #[cfg(windows)]
    {
        let app = app.clone();
        let res = webview.with_webview(move |w| {
            if let Err(e) = win::hook(&app, id, &w) {
                eprintln!("blocker: hook failed for tab {id}: {e}");
            }
        });
        if let Err(e) = res {
            eprintln!("blocker: with_webview failed: {e}");
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, id, webview);
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use tauri::webview::PlatformWebview;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_2, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    };
    use webview2_com::{take_pwstr, WebResourceRequestedEventHandler};
    use windows::core::{w, Interface, PWSTR};

    fn read(f: impl FnOnce(&mut PWSTR) -> windows::core::Result<()>) -> String {
        let mut p = PWSTR::null();
        if f(&mut p).is_ok() && !p.is_null() {
            take_pwstr(p)
        } else {
            String::new()
        }
    }

    pub fn hook(app: &AppHandle, id: u32, w: &PlatformWebview) -> windows::core::Result<()> {
        unsafe {
            let core = w.controller().CoreWebView2()?;
            let env = core.cast::<ICoreWebView2_2>()?.Environment()?;
            core.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;

            let app = app.clone();
            let handler = WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
                let (Some(args), Some(sender)) = (args, sender) else { return Ok(()) };
                let req = args.Request()?;
                let uri = read(|p| req.Uri(p));

                // Privacy signals on every request.
                if let Ok(h) = req.Headers() {
                    let _ = h.SetHeader(w!("Sec-GPC"), w!("1"));
                    let _ = h.SetHeader(w!("DNT"), w!("1"));
                }

                let st = app.state::<BlockerState>();
                let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
                let _ = args.ResourceContext(&mut ctx);
                // Top-level / frame documents are navigations, not trackers.
                if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    return Ok(());
                }
                let page = read(|p| sender.Source(p));
                if st.enabled.load(Ordering::Relaxed) {
                    if let Some(host) = st.rules.should_block(&page, &uri) {
                        let resp = env.CreateWebResourceResponse(None, 403, w!("Blocked"), w!(""))?;
                        args.SetResponse(&resp)?;
                        record(&app, id, host);
                        return Ok(());
                    }
                }
                // Scripts that are not trackers go through the script guard.
                if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT {
                    crate::scriptguard::win::intercept(&app, id, &env, &args, &req, &uri, &page)?;
                }
                Ok(())
            }));
            let mut token = 0i64;
            core.add_WebResourceRequested(&handler, &mut token)?;
        }
        Ok(())
    }
}
