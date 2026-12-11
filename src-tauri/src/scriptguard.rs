//! Script guard ("Script-Schutz"): checks JavaScript before the page runs it.
//!
//! * External scripts: the WebView2 request filter (blocker.rs) hands every
//!   SCRIPT request to `win::intercept`. It takes a deferral, fetches the script
//!   itself (tokio task, never on the UI thread), scans it with
//!   scriptguard_rules, then — back on the UI thread — serves the very same
//!   bytes or answers 403. Timeouts / errors fail open (WebView2 then loads the
//!   script itself) and are counted as "nicht geprüft".
//! * Top-level navigations: `check_navigation` (called from lib.rs'
//!   on_navigation) scores the URL; risky ones are cancelled and the UI shows
//!   a warning interstitial until the user goes back or proceeds.
//!
//! Inline `<script>` blocks of HTML documents are NOT scanned: that would mean
//! re-fetching documents (POST bodies, cookies, one-time redirects), which can
//! change server state or break logins.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, EventTarget, Manager, Url};

use crate::scriptguard_rules::{self as rules, Level, Verdict};
use crate::winctx::{TabRef, WinCtx};

const SETTING_KEY: &str = "script_guard";
const EMIT_INTERVAL: Duration = Duration::from_millis(200);
const FINDINGS_KEEP: usize = 8;
const CACHE_CAP: usize = 1024;
/// Whole fetch + scan budget per script; afterwards: fail open.
#[cfg_attr(not(windows), allow(dead_code))]
const FETCH_TIMEOUT: Duration = Duration::from_secs(3);
/// At most this many scripts are held back at once; further ones load
/// unchecked (no deferral), so a slow network can never stall a page.
#[cfg_attr(not(windows), allow(dead_code))]
const MAX_INFLIGHT: usize = 12;
/// Kill switch: after this many unchecked results in a row (network broken,
/// TLS interception, proxy …) interception pauses for `SUSPEND_FOR`.
#[cfg_attr(not(windows), allow(dead_code))]
const TRIP_AFTER: u32 = 10;
#[cfg_attr(not(windows), allow(dead_code))]
const SUSPEND_FOR: Duration = Duration::from_secs(120);
/// Bigger scripts are passed through unscanned.
#[cfg_attr(not(windows), allow(dead_code))]
const MAX_SCRIPT_BYTES: usize = 6 * 1024 * 1024;

#[derive(Serialize, Clone)]
pub struct FindingOut {
    host: String,
    category: &'static str,
    /// "blocked" or "warn"
    level: &'static str,
    score: u32,
    rule: &'static str,
}

#[derive(Default)]
struct TabGuard {
    scanned: u32,
    blocked: u32,
    unchecked: u32,
    findings: VecDeque<FindingOut>,
    last_emit: Option<Instant>,
    dirty: bool,
}

#[derive(Clone, Copy)]
#[cfg_attr(not(windows), allow(dead_code))]
struct CachedVerdict {
    level: Level,
    score: u32,
    category: Option<rules::Category>,
    /// Strongest single rule, shown as a tooltip in the UI.
    rule: &'static str,
}

#[derive(Default)]
struct VerdictCache {
    map: HashMap<[u8; 32], CachedVerdict>,
    order: VecDeque<[u8; 32]>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl VerdictCache {
    fn get(&mut self, k: &[u8; 32]) -> Option<CachedVerdict> {
        let v = *self.map.get(k)?;
        // move to the back (most recently used)
        if let Some(pos) = self.order.iter().position(|x| x == k) {
            self.order.remove(pos);
        }
        self.order.push_back(*k);
        Some(v)
    }
    fn put(&mut self, k: [u8; 32], v: CachedVerdict) {
        if self.map.insert(k, v).is_none() {
            self.order.push_back(k);
        }
        while self.order.len() > CACHE_CAP {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
    }
}

pub struct GuardState {
    enabled: AtomicBool,
    loaded: AtomicBool,
    scanned_total: AtomicU64,
    blocked_total: AtomicU64,
    tabs: Mutex<HashMap<String, TabGuard>>,
    cache: Mutex<VerdictCache>,
    /// Session allowlist of hosts (or full URLs) the user chose to open anyway.
    allow: Mutex<HashSet<String>>,
    #[cfg_attr(not(windows), allow(dead_code))]
    client: Mutex<Option<reqwest::Client>>,
    /// Client of private windows: goes through their proxy (DoH), keyed by proxy URL.
    #[cfg_attr(not(windows), allow(dead_code))]
    private_client: Mutex<Option<(String, reqwest::Client)>>,
    #[cfg_attr(not(windows), allow(dead_code))]
    inflight: std::sync::Arc<tokio::sync::Semaphore>,
    /// consecutive unchecked results (kill switch)
    #[cfg_attr(not(windows), allow(dead_code))]
    fails: std::sync::atomic::AtomicU32,
    #[cfg_attr(not(windows), allow(dead_code))]
    suspended_until: Mutex<Option<Instant>>,
}

impl Default for GuardState {
    fn default() -> Self {
        GuardState {
            enabled: AtomicBool::new(true),
            loaded: AtomicBool::new(false),
            scanned_total: AtomicU64::new(0),
            blocked_total: AtomicU64::new(0),
            tabs: Mutex::new(HashMap::new()),
            cache: Mutex::new(VerdictCache::default()),
            allow: Mutex::new(HashSet::new()),
            client: Mutex::new(None),
            private_client: Mutex::new(None),
            inflight: std::sync::Arc::new(tokio::sync::Semaphore::new(MAX_INFLIGHT)),
            fails: std::sync::atomic::AtomicU32::new(0),
            suspended_until: Mutex::new(None),
        }
    }
}

impl GuardState {
    #[cfg_attr(not(windows), allow(dead_code))]
    fn client(&self) -> Option<reqwest::Client> {
        let mut g = self.client.lock().unwrap();
        if g.is_none() {
            *g = reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(3))
                .redirect(reqwest::redirect::Policy::limited(5))
                .build()
                .ok();
        }
        g.clone()
    }

    /// Script fetches of private tabs must take the same encrypted path as
    /// the tab itself (never the system resolver). None -> fail open.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn private_client(&self, proxy: Option<String>) -> Option<reqwest::Client> {
        let proxy = proxy?;
        let mut g = self.private_client.lock().unwrap();
        if let Some((p, c)) = g.as_ref() {
            if *p == proxy {
                return Some(c.clone());
            }
        }
        let c = reqwest::Client::builder()
            .proxy(reqwest::Proxy::all(&proxy).ok()?)
            .connect_timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::limited(5))
            .https_only(true)
            .build()
            .ok()?;
        *g = Some((proxy, c.clone()));
        Some(c)
    }
}

#[derive(Serialize, Clone)]
struct GuardStats {
    id: u32,
    scanned: u32,
    blocked: u32,
    unchecked: u32,
    findings: Vec<FindingOut>,
}

#[derive(Serialize, Clone)]
struct ReasonOut {
    code: &'static str,
    detail: String,
}

#[derive(Serialize, Clone)]
struct GuardWarning {
    id: u32,
    url: String,
    score: u32,
    reasons: Vec<ReasonOut>,
}

#[derive(Serialize)]
pub struct GuardStatus {
    enabled: bool,
    scanned_total: u64,
    blocked_total: u64,
}

fn ensure_loaded(app: &AppHandle) {
    let st = app.state::<GuardState>();
    if st.loaded.load(Ordering::Relaxed) || !crate::vault::is_unlocked(app) {
        return;
    }
    if let Some(v) = crate::vault::setting_bool(app, SETTING_KEY) {
        st.enabled.store(v, Ordering::Relaxed);
    }
    st.loaded.store(true, Ordering::Relaxed);
}

/// Vault unlocked: cache the persisted flag and build the HTTP client now
/// (off the main thread) instead of inside the first request handler.
pub fn on_unlock(app: &AppHandle) {
    let st = app.state::<GuardState>();
    st.loaded.store(false, Ordering::Relaxed);
    ensure_loaded(app);
    let _ = st.client();
}

/// Hot path (main thread, per request / navigation): atomics only.
fn enabled(app: &AppHandle) -> bool {
    app.state::<GuardState>().enabled.load(Ordering::Relaxed)
}

fn snapshot(tab: &TabRef, t: &TabGuard) -> GuardStats {
    GuardStats {
        id: tab.id,
        scanned: t.scanned,
        blocked: t.blocked,
        unchecked: t.unchecked,
        findings: t.findings.iter().cloned().collect(),
    }
}

fn emit_raw(app: &AppHandle, tab: &TabRef, stats: GuardStats) {
    let _ = app.emit_to(EventTarget::webview(&tab.ui), "guard-stats", stats);
}

/// Main-frame navigation started: reset this tab's counters.
pub fn reset_tab(app: &AppHandle, tab: &TabRef) {
    let st = app.state::<GuardState>();
    let stats = {
        let mut tabs = st.tabs.lock().unwrap();
        let t = tabs.entry(tab.label.clone()).or_default();
        *t = TabGuard::default();
        snapshot(tab, t)
    };
    emit_raw(app, tab, stats);
}

pub fn forget_tab(app: &AppHandle, tab: &TabRef) {
    app.state::<GuardState>().tabs.lock().unwrap().remove(&tab.label);
}

/// A window closed: drop the stats of all its tabs.
pub fn forget_window(app: &AppHandle, ctx: &crate::winctx::WinCtx) {
    app.state::<GuardState>().tabs.lock().unwrap().retain(|label, _| ctx.tab_id(label).is_none());
}

#[cfg_attr(not(windows), allow(dead_code))]
enum Outcome {
    Clean,
    Warn(String, CachedVerdict),
    Blocked(String, CachedVerdict),
    Unchecked,
}

/// Count one script result; emits to the UI at most ~5/s per tab.
#[cfg_attr(not(windows), allow(dead_code))]
fn record(app: &AppHandle, tab: &TabRef, outcome: &Outcome) {
    let st = app.state::<GuardState>();
    if !matches!(outcome, Outcome::Unchecked) {
        st.scanned_total.fetch_add(1, Ordering::Relaxed);
    }
    if matches!(outcome, Outcome::Blocked(..)) {
        st.blocked_total.fetch_add(1, Ordering::Relaxed);
    }
    let (send_now, flush) = {
        let mut tabs = st.tabs.lock().unwrap();
        let t = tabs.entry(tab.label.clone()).or_default();
        let finding = |host: &str, v: &CachedVerdict, level| FindingOut {
            host: host.to_string(),
            category: v.category.map(|c| c.code()).unwrap_or("obfuscation"),
            level,
            score: v.score,
            rule: v.rule,
        };
        match outcome {
            Outcome::Clean => t.scanned += 1,
            Outcome::Unchecked => t.unchecked += 1,
            Outcome::Warn(h, v) => {
                t.scanned += 1;
                t.findings.push_front(finding(h, v, "warn"));
            }
            Outcome::Blocked(h, v) => {
                t.scanned += 1;
                t.blocked += 1;
                t.findings.push_front(finding(h, v, "blocked"));
            }
        }
        t.findings.truncate(FINDINGS_KEEP);
        if t.last_emit.is_none_or(|l| l.elapsed() >= EMIT_INTERVAL) {
            t.last_emit = Some(Instant::now());
            t.dirty = false;
            (Some(snapshot(tab, t)), false)
        } else {
            let first = !t.dirty;
            t.dirty = true;
            (None, first)
        }
    };
    if let Some(stats) = send_now {
        emit_raw(app, tab, stats);
    } else if flush {
        schedule_flush(app, tab);
    }
}

/// Kill switch bookkeeping (see TRIP_AFTER).
#[cfg(windows)]
fn note_result(app: &AppHandle, unchecked: bool) {
    let st = app.state::<GuardState>();
    if !unchecked {
        st.fails.store(0, Ordering::Relaxed);
        return;
    }
    if st.fails.fetch_add(1, Ordering::Relaxed) + 1 == TRIP_AFTER {
        *st.suspended_until.lock().unwrap() = Some(Instant::now() + SUSPEND_FOR);
        st.fails.store(0, Ordering::Relaxed);
        crate::diag::log(format!(
            "script guard: {TRIP_AFTER} scripts in a row could not be checked; interception paused for {}s (fail open)",
            SUSPEND_FOR.as_secs()
        ));
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn schedule_flush(app: &AppHandle, tab: &TabRef) {
    let app = app.clone();
    let tab = tab.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(EMIT_INTERVAL).await;
        let st = app.state::<GuardState>();
        let stats = {
            let mut tabs = st.tabs.lock().unwrap();
            match tabs.get_mut(&tab.label) {
                Some(t) if t.dirty => {
                    t.dirty = false;
                    t.last_emit = Some(Instant::now());
                    Some(snapshot(&tab, t))
                }
                _ => None,
            }
        };
        if let Some(stats) = stats {
            emit_raw(&app, &tab, stats);
        }
    });
}

/* ----------------------------------------------------------- navigation */

fn allow_key(url: &Url) -> String {
    match url.host_str() {
        Some(h) => h.to_ascii_lowercase(),
        None => url.as_str().to_string(),
    }
}

/// Called for every top-level navigation of a tab. Returns false (= cancel)
/// and asks the UI to show the warning interstitial for risky URLs.
pub fn check_navigation(app: &AppHandle, tab: &TabRef, url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https" | "data") || !enabled(app) {
        return true;
    }
    if app.state::<GuardState>().allow.lock().unwrap().contains(&allow_key(url)) {
        return true;
    }
    let reasons = rules::check_url(url.as_str());
    let score = rules::url_score(&reasons);
    if score < rules::URL_WARN_SCORE {
        return true;
    }
    let shown = if url.scheme() == "data" {
        url.as_str().chars().take(80).collect()
    } else {
        url.as_str().to_string()
    };
    let _ = app.emit_to(
        EventTarget::webview(&tab.ui),
        "guard-warning",
        GuardWarning {
            id: tab.id,
            url: shown,
            score,
            reasons: reasons.into_iter().map(|r| ReasonOut { code: r.code, detail: r.detail }).collect(),
        },
    );
    false
}

/* ------------------------------------------------------------- commands */

#[tauri::command]
pub async fn guard_status(app: AppHandle) -> GuardStatus {
    ensure_loaded(&app);
    let st = app.state::<GuardState>();
    GuardStatus {
        enabled: st.enabled.load(Ordering::Relaxed),
        scanned_total: st.scanned_total.load(Ordering::Relaxed),
        blocked_total: st.blocked_total.load(Ordering::Relaxed),
    }
}

#[tauri::command]
pub async fn guard_set_enabled(app: AppHandle, enabled: bool) -> Result<(), String> {
    let st = app.state::<GuardState>();
    st.enabled.store(enabled, Ordering::Relaxed);
    st.loaded.store(true, Ordering::Relaxed);
    *st.suspended_until.lock().unwrap() = None;
    crate::vault::set_setting_bool(&app, SETTING_KEY, enabled)
}

/// "Trotzdem öffnen": allow the host for this session and load the page.
#[tauri::command]
pub async fn guard_proceed(app: AppHandle, webview: tauri::Webview, id: u32, url: String) -> Result<(), String> {
    crate::vault::require_unlocked(&app)?;
    let u = Url::parse(&url).map_err(|e| e.to_string())?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err("only http(s) pages can be opened anyway".into());
    }
    app.state::<GuardState>().allow.lock().unwrap().insert(allow_key(&u));
    let ctx = WinCtx::from_ui(webview.label()).ok_or("not allowed")?;
    if ctx.private.is_some() {
        // HTTPS-only + cookie question still apply
        return crate::private::navigate_tab(&app, &ctx, id, u).await;
    }
    let wv = app.get_webview(&ctx.tab_label(id)).ok_or("tab missing")?;
    wv.navigate(u).map_err(|e| e.to_string())
}

/// "Zurück": the navigation was already cancelled; report where the tab is
/// (its last real page, or None for a fresh tab) so the UI can resync.
#[tauri::command]
pub fn guard_back(app: AppHandle, webview: tauri::Webview, id: u32) -> Option<String> {
    let ctx = WinCtx::from_ui(webview.label())?;
    let wv = app.get_webview(&ctx.tab_label(id))?;
    let u = wv.url().ok()?;
    matches!(u.scheme(), "http" | "https").then(|| u.to_string())
}

/* --------------------------------------------------------- scanning core */

#[cfg_attr(not(windows), allow(dead_code))]
fn to_cached(v: &Verdict) -> CachedVerdict {
    let rule = v.findings.iter().max_by_key(|f| f.score).map(|f| f.rule).unwrap_or("");
    CachedVerdict { level: v.level, score: v.score, category: v.category, rule }
}

/// Verdict for a script body, cached by SHA-256 (scanning runs off the async
/// executor because large bundles take tens of milliseconds).
#[cfg_attr(not(windows), allow(dead_code))]
async fn verdict_for(app: &AppHandle, body: std::sync::Arc<Vec<u8>>, script_url: String, page_url: String) -> CachedVerdict {
    use sha2::{Digest, Sha256};
    let key: [u8; 32] = Sha256::digest(&body[..]).into();
    if let Some(v) = app.state::<GuardState>().cache.lock().unwrap().get(&key) {
        return v;
    }
    let v = tauri::async_runtime::spawn_blocking(move || {
        let text = String::from_utf8_lossy(&body);
        to_cached(&rules::scan_script(&text, &script_url, &page_url))
    })
    .await
    .unwrap_or(CachedVerdict { level: Level::Clean, score: 0, category: None, rule: "" });
    app.state::<GuardState>().cache.lock().unwrap().put(key, v);
    v
}

#[cfg(windows)]
pub mod win {
    use super::*;
    use std::sync::Arc;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Deferral, ICoreWebView2Environment, ICoreWebView2WebResourceRequest,
        ICoreWebView2WebResourceRequestedEventArgs,
    };
    use webview2_com::take_pwstr;
    use windows::core::{BOOL, HSTRING, PWSTR};
    use windows::Win32::UI::Shell::SHCreateMemStream;

    /// COM objects of one deferred request. WebView2 objects are
    /// single-threaded: they are only *moved* through the async task and
    /// touched again exclusively on the UI (main) thread.
    struct Pending {
        env: ICoreWebView2Environment,
        args: ICoreWebView2WebResourceRequestedEventArgs,
        deferral: ICoreWebView2Deferral,
    }
    // SAFETY: see above — never used off the main thread.
    unsafe impl Send for Pending {}

    enum Answer {
        /// Let WebView2 load the script itself (fail open).
        PassThrough,
        Serve { status: u16, reason: String, headers: String, body: Arc<Vec<u8>> },
        Block,
    }

    /// Request headers that must not be forwarded to our own fetch.
    const SKIP_REQ: &[&str] = &[
        "host", "accept-encoding", "connection", "content-length", "if-none-match",
        "if-modified-since", "range", "if-range", "upgrade", "te", "proxy-connection",
    ];
    /// Response headers that no longer match the decoded body we serve.
    const SKIP_RESP: &[&str] = &[
        "content-encoding", "content-length", "transfer-encoding", "connection", "keep-alive",
        "set-cookie", "set-cookie2", "alt-svc", "trailer", "upgrade",
    ];

    fn read(f: impl FnOnce(&mut PWSTR) -> windows::core::Result<()>) -> String {
        let mut p = PWSTR::null();
        if f(&mut p).is_ok() && !p.is_null() {
            take_pwstr(p)
        } else {
            String::new()
        }
    }

    unsafe fn request_headers(req: &ICoreWebView2WebResourceRequest) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let Ok(h) = req.Headers() else { return out };
        let Ok(it) = h.GetIterator() else { return out };
        let mut has = BOOL(0);
        while it.HasCurrentHeader(&mut has).is_ok() && has.as_bool() && out.len() < 64 {
            let mut n = PWSTR::null();
            let mut v = PWSTR::null();
            if it.GetCurrentHeader(&mut n, &mut v).is_ok() {
                out.push((take_pwstr(n), take_pwstr(v)));
            }
            let mut next = BOOL(0);
            if it.MoveNext(&mut next).is_err() || !next.as_bool() {
                break;
            }
        }
        out
    }

    fn host(u: &str) -> String {
        rules::host_of(u).unwrap_or_default()
    }

    fn same_site(a: &str, b: &str) -> bool {
        let (a, b) = (host(a), host(b));
        !a.is_empty() && rules::registrable_domain(&a) == rules::registrable_domain(&b)
    }

    /// Owns a deferred request until it is answered. If the task ends in any
    /// other way (panic, abort, early return), Drop still completes the
    /// deferral on the main thread with no response, i.e. WebView2 loads the
    /// script itself. The main thread never waits for the task.
    struct DeferGuard {
        app: AppHandle,
        p: Option<Pending>,
    }

    impl DeferGuard {
        fn answer(mut self, answer: Answer) {
            if let Some(p) = self.p.take() {
                post_finish(&self.app, p, answer);
            }
        }
    }

    impl Drop for DeferGuard {
        fn drop(&mut self) {
            if let Some(p) = self.p.take() {
                post_finish(&self.app, p, Answer::PassThrough);
            }
        }
    }

    fn post_finish(app: &AppHandle, p: Pending, answer: Answer) {
        if let Err(e) = app.run_on_main_thread(move || finish(p, answer)) {
            crate::diag::log(format!("script guard: could not complete deferral: {e}"));
        }
    }

    /// Called on the UI thread from the blocker's WebResourceRequested
    /// handler for every SCRIPT request that was not blocked as a tracker.
    /// Must return fast: no locks held long, no waiting, no network here.
    pub fn intercept(
        app: &AppHandle,
        tab: &TabRef,
        env: &ICoreWebView2Environment,
        args: &ICoreWebView2WebResourceRequestedEventArgs,
        req: &ICoreWebView2WebResourceRequest,
        uri: &str,
        page: &str,
    ) -> windows::core::Result<()> {
        if !enabled(app) || !(uri.starts_with("https://") || uri.starts_with("http://")) {
            return Ok(());
        }
        let st = app.state::<GuardState>();
        {
            let mut s = st.suspended_until.lock().unwrap();
            match *s {
                Some(until) if Instant::now() < until => return Ok(()), // kill switch: fail open
                Some(_) => *s = None,
                None => {}
            }
        }
        unsafe {
            let method = read(|p| req.Method(p));
            if !method.eq_ignore_ascii_case("GET") {
                return Ok(());
            }
            // Too many scripts in flight: let this one load unchecked.
            let Ok(permit) = st.inflight.clone().try_acquire_owned() else {
                record(app, tab, &Outcome::Unchecked);
                return Ok(());
            };
            let client = match tab.private {
                Some(_) => st.private_client(crate::private_net::reqwest_proxy(app)),
                None => st.client(),
            };
            let Some(client) = client else { return Ok(()) };
            let headers = request_headers(req);
            let deferral = args.GetDeferral()?;
            let guard = DeferGuard {
                app: app.clone(),
                p: Some(Pending { env: env.clone(), args: args.clone(), deferral }),
            };
            let (app, tab, uri, page) = (app.clone(), tab.clone(), uri.to_string(), page.to_string());

            tauri::async_runtime::spawn(async move {
                let _permit = permit;
                let answer = match tokio::time::timeout(
                    FETCH_TIMEOUT,
                    fetch_and_scan(&app, &client, &uri, &page, headers),
                )
                .await
                {
                    Ok((answer, outcome)) => {
                        note_result(&app, matches!(outcome, Outcome::Unchecked));
                        record(&app, &tab, &outcome);
                        answer
                    }
                    Err(_) => {
                        log_fail(&uri, "timeout");
                        note_result(&app, true);
                        record(&app, &tab, &Outcome::Unchecked);
                        Answer::PassThrough
                    }
                };
                guard.answer(answer);
            });
        }
        Ok(())
    }

    /// First few fetch failures of a session go to the log (host only).
    fn log_fail(uri: &str, why: &str) {
        use std::sync::atomic::AtomicU32;
        static N: AtomicU32 = AtomicU32::new(0);
        if N.fetch_add(1, Ordering::Relaxed) < 20 {
            crate::diag::log(format!("script guard: {} not checked ({why})", crate::diag::url_kind(uri)));
        }
    }

    async fn fetch_and_scan(
        app: &AppHandle,
        client: &reqwest::Client,
        uri: &str,
        page: &str,
        headers: Vec<(String, String)>,
    ) -> (Answer, Outcome) {
        let mut rb = client.get(uri).header("Accept-Encoding", "identity");
        let first_party = same_site(uri, page);
        for (n, v) in headers {
            let ln = n.to_ascii_lowercase();
            // Cookies only to the page's own site (never leak them to third parties).
            if SKIP_REQ.contains(&ln.as_str()) || (ln == "cookie" && !first_party) {
                continue;
            }
            rb = rb.header(n, v);
        }
        let resp = match rb.send().await {
            Ok(r) => r,
            Err(e) => {
                log_fail(uri, &format!("{}", e.without_url()));
                return (Answer::PassThrough, Outcome::Unchecked);
            }
        };
        let status = resp.status();
        if status.as_u16() != 200 {
            // Errors, 204, 206 …: let WebView2 handle them as usual.
            return (Answer::PassThrough, Outcome::Unchecked);
        }
        if resp.content_length().is_some_and(|l| l as usize > MAX_SCRIPT_BYTES) {
            return (Answer::PassThrough, Outcome::Unchecked);
        }
        let mut hdrs = String::new();
        for (n, v) in resp.headers() {
            if SKIP_RESP.contains(&n.as_str()) {
                continue;
            }
            if let Ok(v) = v.to_str() {
                hdrs.push_str(n.as_str());
                hdrs.push_str(": ");
                hdrs.push_str(v);
                hdrs.push_str("\r\n");
            }
        }
        let reason = status.canonical_reason().unwrap_or("OK").to_string();
        let mut body = Vec::new();
        let mut resp = resp;
        loop {
            match resp.chunk().await {
                Ok(Some(c)) => {
                    body.extend_from_slice(&c);
                    if body.len() > MAX_SCRIPT_BYTES {
                        return (Answer::PassThrough, Outcome::Unchecked);
                    }
                }
                Ok(None) => break,
                Err(_) => return (Answer::PassThrough, Outcome::Unchecked),
            }
        }
        let body = Arc::new(body);
        let v = verdict_for(app, body.clone(), uri.to_string(), page.to_string()).await;
        let h = host(uri);
        match v.level {
            Level::Malicious => (Answer::Block, Outcome::Blocked(h, v)),
            lvl => {
                let outcome = if lvl == Level::Suspicious { Outcome::Warn(h, v) } else { Outcome::Clean };
                (Answer::Serve { status: status.as_u16(), reason, headers: hdrs, body }, outcome)
            }
        }
    }

    /// UI thread: hand the answer to WebView2 and release the deferral.
    fn finish(p: Pending, answer: Answer) {
        unsafe {
            let resp = match answer {
                Answer::PassThrough => None,
                Answer::Block => p
                    .env
                    .CreateWebResourceResponse(None, 403, &HSTRING::from("Blocked by PopBro"), &HSTRING::new())
                    .ok(),
                Answer::Serve { status, reason, headers, body } => {
                    let stream = SHCreateMemStream(Some(&body[..]));
                    match stream {
                        Some(s) => p
                            .env
                            .CreateWebResourceResponse(&s, status as i32, &HSTRING::from(reason), &HSTRING::from(headers))
                            .ok(),
                        None => None, // out of memory: fall back to the normal load
                    }
                }
            };
            if let Some(r) = resp {
                let _ = p.args.SetResponse(&r);
            }
            let _ = p.deferral.Complete();
        }
    }
}
