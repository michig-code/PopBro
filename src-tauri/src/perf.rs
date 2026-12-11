//! Performance limiter: sleeping tabs (WebView2 TrySuspend + low memory
//! target), live RAM / CPU numbers of all browser processes, an optional CPU
//! cap per page process (Windows job objects) and a frame-rate cap for pages
//! (requestAnimationFrame throttle). Also tab audio (playing / mute) for the
//! tab bar and the Dynamic Island.

use crate::winctx::{TabRef, WinCtx};
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use tauri::{AppHandle, Manager, Webview};

/// Frame-rate cap for page animations, 0 = off.
static FPS_CAP: AtomicU32 = AtomicU32::new(0);
/// CPU cap per page process in percent of the whole machine, 0 = off.
static CPU_CAP: AtomicU32 = AtomicU32::new(0);

/// Script installed in every tab: throttles requestAnimationFrame to
/// `window.__pbFpsCap` frames per second (0 = untouched). The cap can be
/// changed later by setting that variable (perf_set_limits).
pub fn fps_script() -> String {
    let cap = FPS_CAP.load(Ordering::Relaxed);
    format!(
        r#"(() => {{
  if (window.__pbFpsShim) return;
  window.__pbFpsShim = 1;
  window.__pbFpsCap = {cap};
  const raf = window.requestAnimationFrame.bind(window);
  const caf = window.cancelAnimationFrame.bind(window);
  const queue = new Map();
  let seq = 1e9, pending = 0, last = 0;
  const flush = (t) => {{
    pending = 0;
    const cap = window.__pbFpsCap | 0;
    if (cap > 0 && t - last < 1000 / cap - 2) {{ pending = raf(flush); return; }}
    last = t;
    const cbs = [...queue.values()];
    queue.clear();
    for (const cb of cbs) {{ try {{ cb(t); }} catch (e) {{ setTimeout(() => {{ throw e; }}); }} }}
  }};
  window.requestAnimationFrame = function (cb) {{
    if (!(window.__pbFpsCap > 0)) return raf(cb);
    const id = ++seq;
    queue.set(id, cb);
    if (!pending) pending = raf(flush);
    return id;
  }};
  window.cancelAnimationFrame = function (id) {{
    if (queue.delete(id)) return;
    caf(id);
  }};
}})();"#
    )
}

#[derive(Serialize, Clone, Default)]
pub struct PerfStats {
    /// Private memory of PopBro + all WebView2 processes, MB.
    ram_mb: u64,
    /// CPU load of those processes since the last call, percent of the machine.
    cpu: f64,
    processes: u32,
    /// Page processes currently under the CPU cap.
    capped: u32,
    cpu_cap: u32,
    fps_cap: u32,
}

fn only_main(webview: &Webview) -> Result<WinCtx, String> {
    match WinCtx::from_ui(webview.label()) {
        Some(c) => Ok(c),
        None => Err("not allowed".into()),
    }
}

fn tab_webview(app: &AppHandle, webview: &Webview, id: u32) -> Result<Option<Webview>, String> {
    let ctx = only_main(webview)?;
    Ok(app.get_webview(&ctx.tab_label(id)))
}

/// Put a hidden background tab to sleep: no timers, no rendering, memory
/// trimmed. WebView2 wakes it by itself when it is shown again.
#[tauri::command]
pub fn tab_sleep(app: AppHandle, webview: Webview, id: u32) -> Result<(), String> {
    let Some(wv) = tab_webview(&app, &webview, id)? else { return Ok(()) };
    let _ = wv.hide();
    #[cfg(windows)]
    wv.with_webview(|w| win::sleep(&w, true)).map_err(|e| e.to_string())?;
    Ok(())
}

/// Tab is in front again: normal memory target (resume happens on show).
#[tauri::command]
pub fn tab_wake(app: AppHandle, webview: Webview, id: u32) -> Result<(), String> {
    let Some(wv) = tab_webview(&app, &webview, id)? else { return Ok(()) };
    #[cfg(windows)]
    wv.with_webview(|w| win::sleep(&w, false)).map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    let _ = wv;
    Ok(())
}

#[tauri::command]
pub fn tab_set_muted(app: AppHandle, webview: Webview, id: u32, muted: bool) -> Result<(), String> {
    let Some(wv) = tab_webview(&app, &webview, id)? else { return Ok(()) };
    #[cfg(windows)]
    wv.with_webview(move |w| win::set_muted(&w, muted)).map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    let _ = (wv, muted);
    Ok(())
}

/// Set the CPU cap (percent per page process, 0 = off) and the frame-rate
/// cap for pages (0 = off). Applies to open tabs right away.
#[tauri::command]
pub fn perf_set_limits(app: AppHandle, webview: Webview, cpu: u32, fps: u32) -> Result<(), String> {
    only_main(&webview)?;
    let cpu = if cpu == 0 { 0 } else { cpu.clamp(5, 100) };
    let fps = if fps == 0 { 0 } else { fps.clamp(10, 240) };
    CPU_CAP.store(cpu, Ordering::Relaxed);
    FPS_CAP.store(fps, Ordering::Relaxed);
    let js = format!("window.__pbFpsCap = {fps};");
    for (label, wv) in app.webviews() {
        if label.starts_with("tab-") || label.starts_with("ptab-") {
            let _ = wv.eval(&js);
        }
    }
    #[cfg(windows)]
    win::update_caps(cpu);
    crate::diag::log(format!("perf limits: cpu {cpu}%, fps {fps}"));
    Ok(())
}

#[tauri::command]
pub async fn perf_stats(app: AppHandle, webview: Webview) -> Result<PerfStats, String> {
    only_main(&webview)?;
    #[cfg(windows)]
    {
        let procs = win::collect_processes(&app).await;
        Ok(win::stats(&procs))
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Ok(PerfStats::default())
    }
}

/// Hook a freshly created tab webview: audio playing / muted events.
pub fn install(app: &AppHandle, tab: &TabRef, webview: &Webview) {
    #[cfg(windows)]
    {
        let app = app.clone();
        let tab = tab.clone();
        if let Err(e) = webview.with_webview(move |w| {
            if let Err(e) = win::hook_audio(&app, &tab, &w) {
                crate::diag::log(format!("perf: audio hook failed for {}: {e}", tab.label));
            }
        }) {
            crate::diag::log(format!("perf: with_webview failed: {e}"));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, tab, webview);
    }
}

#[cfg(windows)]
pub(crate) mod win {
    use super::*;
    use std::collections::{HashMap, HashSet};
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;
    use tauri::webview::PlatformWebview;
    use webview2_com::IsDocumentPlayingAudioChangedEventHandler;
    use webview2_com::IsMutedChangedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Environment8, ICoreWebView2_19, ICoreWebView2_2, ICoreWebView2_3, ICoreWebView2_8,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        COREWEBVIEW2_PROCESS_KIND, COREWEBVIEW2_PROCESS_KIND_RENDERER,
    };
    use webview2_com::TrySuspendCompletedHandler;
    use windows::core::{Interface, BOOL, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectCpuRateControlInformation, SetInformationJobObject,
        JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0,
        JOB_OBJECT_CPU_RATE_CONTROL, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE, JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
    };
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
        PROCESS_TERMINATE,
    };

    #[derive(Default)]
    struct State {
        /// pid -> total CPU time (100 ns units) at the last sample
        cpu: HashMap<u32, u64>,
        last: Option<Instant>,
        /// pid -> job handle (as isize: HANDLE is not Send)
        jobs: HashMap<u32, isize>,
    }

    fn state() -> &'static Mutex<State> {
        static S: OnceLock<Mutex<State>> = OnceLock::new();
        S.get_or_init(|| Mutex::new(State::default()))
    }

    pub fn sleep(w: &PlatformWebview, on: bool) {
        let run = || -> windows::core::Result<()> {
            unsafe {
                let core = w.controller().CoreWebView2()?;
                if let Ok(c19) = core.cast::<ICoreWebView2_19>() {
                    let level = if on { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
                    let _ = c19.SetMemoryUsageTargetLevel(level);
                }
                if on {
                    let c3 = core.cast::<ICoreWebView2_3>()?;
                    let handler = TrySuspendCompletedHandler::create(Box::new(|_res, _ok| Ok(())));
                    c3.TrySuspend(&handler)?;
                }
                Ok(())
            }
        };
        if let Err(e) = run() {
            crate::diag::log(format!("perf: sleep({on}) failed: {e}"));
        }
    }

    pub fn set_muted(w: &PlatformWebview, muted: bool) {
        let run = || -> windows::core::Result<()> {
            unsafe {
                let core = w.controller().CoreWebView2()?;
                core.cast::<ICoreWebView2_8>()?.SetIsMuted(muted)
            }
        };
        if let Err(e) = run() {
            crate::diag::log(format!("perf: mute failed: {e}"));
        }
    }

    fn emit_audio(app: &AppHandle, tab: &TabRef, c8: &ICoreWebView2_8) {
        let mut playing = BOOL(0);
        let mut muted = BOOL(0);
        unsafe {
            let _ = c8.IsDocumentPlayingAudio(&mut playing);
            let _ = c8.IsMuted(&mut muted);
        }
        crate::emit_ui(
            app,
            &tab.ui,
            "tab-audio",
            serde_json::json!({ "id": tab.id, "playing": playing.as_bool(), "muted": muted.as_bool() }),
        );
    }

    pub fn hook_audio(app: &AppHandle, tab: &TabRef, w: &PlatformWebview) -> windows::core::Result<()> {
        unsafe {
            let core = w.controller().CoreWebView2()?;
            let c8 = core.cast::<ICoreWebView2_8>()?;
            let mut token = 0i64;
            let (a1, t1) = (app.clone(), tab.clone());
            let h1 = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(c8) = sender.and_then(|s| s.cast::<ICoreWebView2_8>().ok()) {
                    emit_audio(&a1, &t1, &c8);
                }
                Ok(())
            }));
            c8.add_IsDocumentPlayingAudioChanged(&h1, &mut token)?;
            let (a2, t2) = (app.clone(), tab.clone());
            let h2 = IsMutedChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(c8) = sender.and_then(|s| s.cast::<ICoreWebView2_8>().ok()) {
                    emit_audio(&a2, &t2, &c8);
                }
                Ok(())
            }));
            c8.add_IsMutedChanged(&h2, &mut token)?;
        }
        Ok(())
    }

    /// (pid, is page renderer) of every WebView2 process: the UI's environment
    /// and the tabs' environment (they may differ).
    pub async fn collect_processes(app: &AppHandle) -> Vec<(u32, bool)> {
        let mut reps: Vec<Webview> = Vec::new();
        let mut have_tab = false;
        for (label, wv) in app.webviews() {
            if label == "ui" {
                reps.push(wv);
            } else if label.starts_with("tab-") && !have_tab {
                have_tab = true;
                reps.push(wv);
            }
        }
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for wv in reps {
            let (tx, rx) = tokio::sync::oneshot::channel::<Vec<(u32, bool)>>();
            let sent = wv.with_webview(move |w| {
                let run = || -> windows::core::Result<Vec<(u32, bool)>> {
                    unsafe {
                        let core = w.controller().CoreWebView2()?;
                        let env = core.cast::<ICoreWebView2_2>()?.Environment()?.cast::<ICoreWebView2Environment8>()?;
                        let list = env.GetProcessInfos()?;
                        let mut n = 0u32;
                        list.Count(&mut n)?;
                        let mut v = Vec::new();
                        for i in 0..n {
                            let info = list.GetValueAtIndex(i)?;
                            let mut pid = 0i32;
                            info.ProcessId(&mut pid)?;
                            let mut kind = COREWEBVIEW2_PROCESS_KIND(0);
                            let _ = info.Kind(&mut kind);
                            v.push((pid as u32, kind == COREWEBVIEW2_PROCESS_KIND_RENDERER));
                        }
                        Ok(v)
                    }
                };
                let _ = tx.send(run().unwrap_or_default());
            });
            if sent.is_err() {
                continue;
            }
            if let Ok(Ok(v)) = tokio::time::timeout(std::time::Duration::from_secs(2), rx).await {
                for p in v {
                    if seen.insert(p.0) {
                        out.push(p);
                    }
                }
            }
        }
        let me = unsafe { GetCurrentProcessId() };
        if seen.insert(me) {
            out.push((me, false));
        }
        out
    }

    fn ft(f: &FILETIME) -> u64 {
        ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
    }

    unsafe fn sample(pid: u32) -> Option<(u64, u64)> {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
        let mem_ok = GetProcessMemoryInfo(
            h,
            &mut mem as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        )
        .is_ok();
        let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let t_ok = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).is_ok();
        let _ = CloseHandle(h);
        Some((if mem_ok { mem.PrivateUsage as u64 } else { 0 }, if t_ok { ft(&k) + ft(&u) } else { 0 }))
    }

    fn rate_info(cpu: u32) -> JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
        JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
            ControlFlags: if cpu == 0 {
                JOB_OBJECT_CPU_RATE_CONTROL(0)
            } else {
                JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP
            },
            // CpuRate: share of all processors in 1/100 percent
            Anonymous: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0 { CpuRate: cpu.min(100) * 100 },
        }
    }

    unsafe fn set_rate(job: HANDLE, cpu: u32) -> windows::core::Result<()> {
        let info = rate_info(cpu);
        SetInformationJobObject(
            job,
            JobObjectCpuRateControlInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32,
        )
    }

    /// One job per page process, so each page gets the cap on its own and a
    /// busy page cannot slow down the others (or PopBro's own UI).
    unsafe fn cap_process(pid: u32, cpu: u32) -> windows::core::Result<isize> {
        let job = CreateJobObjectW(None, PCWSTR::null())?;
        if let Err(e) = set_rate(job, cpu) {
            let _ = CloseHandle(job);
            return Err(e);
        }
        let p = match OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) {
            Ok(p) => p,
            Err(e) => {
                let _ = CloseHandle(job);
                return Err(e);
            }
        };
        let res = AssignProcessToJobObject(job, p);
        let _ = CloseHandle(p);
        if let Err(e) = res {
            let _ = CloseHandle(job);
            return Err(e);
        }
        Ok(job.0 as isize)
    }

    /// New cap for every process already in a job.
    pub fn update_caps(cpu: u32) {
        let st = state().lock().unwrap();
        for job in st.jobs.values() {
            unsafe {
                let _ = set_rate(HANDLE(*job as *mut core::ffi::c_void), cpu);
            }
        }
    }

    pub fn stats(procs: &[(u32, bool)]) -> PerfStats {
        let cap = CPU_CAP.load(Ordering::Relaxed);
        let mut st = state().lock().unwrap();
        let now = Instant::now();
        let mut ram = 0u64;
        let mut cpu_delta = 0u64;
        let mut fresh = HashMap::new();
        for &(pid, _) in procs {
            let Some((mem, cpu)) = (unsafe { sample(pid) }) else { continue };
            ram += mem;
            if let Some(prev) = st.cpu.get(&pid) {
                cpu_delta += cpu.saturating_sub(*prev);
            }
            fresh.insert(pid, cpu);
        }
        let wall = st.last.map(|l| now.duration_since(l).as_secs_f64()).unwrap_or(0.0);
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
        let cpu = if wall > 0.2 { (cpu_delta as f64 / 1e7) / (wall * cores) * 100.0 } else { 0.0 };
        st.cpu = fresh;
        st.last = Some(now);

        // CPU cap: page renderers only; jobs of ended processes are released.
        let alive: HashSet<u32> = procs.iter().map(|p| p.0).collect();
        st.jobs.retain(|pid, job| {
            let keep = alive.contains(pid);
            if !keep {
                unsafe {
                    let _ = CloseHandle(HANDLE(*job as *mut core::ffi::c_void));
                }
            }
            keep
        });
        if cap > 0 {
            for &(pid, renderer) in procs {
                if !renderer || st.jobs.contains_key(&pid) {
                    continue;
                }
                match unsafe { cap_process(pid, cap) } {
                    Ok(job) => {
                        st.jobs.insert(pid, job);
                    }
                    Err(e) => {
                        // remember the failure as job 0 so we don't retry every few seconds
                        crate::diag::log(format!("perf: CPU cap for pid {pid} failed: {e}"));
                        st.jobs.insert(pid, 0);
                    }
                }
            }
        }
        let capped = if cap > 0 { st.jobs.values().filter(|j| **j != 0).count() as u32 } else { 0 };
        PerfStats {
            ram_mb: ram / (1024 * 1024),
            cpu: (cpu * 10.0).round() / 10.0,
            processes: procs.len() as u32,
            capped,
            cpu_cap: cap,
            fps_cap: FPS_CAP.load(Ordering::Relaxed),
        }
    }
}
