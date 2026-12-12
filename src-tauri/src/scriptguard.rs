//! Script guard ("Script-Schutz"): checks JavaScript of web pages.
//!
//! Every SCRIPT request reaches `win::intercept` (from blocker.rs'
//! WebResourceRequested filter, UI thread). It picks one of three paths:
//!
//! 1. **Cached verdict** (zero cost): the URL was checked before (this session
//!    or an earlier one: known-clean URLs / bodies / hosts are persisted in the
//!    encrypted vault). Clean -> WebView2 loads it normally and the post-load
//!    scan only re-validates it (ETag / Last-Modified, else body hash).
//!    Malicious -> answered with 403 right away, nothing is fetched.
//! 2. **Post-load scan** (no extra network traffic, no delay): WebView2 loads
//!    the script itself; `WebResourceResponseReceived` hands us the very
//!    response it got and `GetContent` its body. We scan that off the UI
//!    thread and cache the verdict. If it turns out malicious, the host is
//!    flagged, the finding is shown and the tab is reloaded once — the reload
//!    is then blocked *before* execution by path 1 / 3.
//! 3. **Pre-execution check** (deferral + own fetch through a shared, pooled
//!    HTTP/2 client with gzip/br, scan, serve the same bytes or 403): only for
//!    script hosts we have not seen clean before (and hosts that already served
//!    something malicious). Cost: one extra download per new script, and the
//!    parser waits for it.
//!
//! Trade-off: checking *everything* before execution doubles every download
//! and stalls the parser on every script — on bundle-heavy sites like
//! DuckDuckGo this ran into the time budget and let scripts through unchecked
//! anyway. Hosts that already served several clean scripts are trusted enough
//! to run first and be checked right after (a compromised known host is still
//! caught, one page load late, and blocked from then on); unknown hosts — where
//! drive-by payloads usually come from — are still checked before they run.
//! If a pre-execution check fails or exceeds its budget, the script falls back
//! to the post-load scan instead of going unchecked.
//!
//! Top-level navigations: `check_navigation` (called from lib.rs'
//! on_navigation) scores the URL; risky ones are cancelled and the UI shows a
//! warning interstitial until the user goes back or proceeds.
//!
//! Inline `<script>` blocks of HTML documents are NOT scanned: that would mean
//! re-fetching documents (POST bodies, cookies, one-time redirects), which can
//! change server state or break logins.
#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::Hash;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, EventTarget, Manager, Url};

use crate::scriptguard_rules::{self as rules, Level, Verdict};
use crate::winctx::{TabRef, WinCtx};

const SETTING_KEY: &str = "script_guard";
/// Vault setting holding the persisted known-clean caches.
const CACHE_KEY: &str = "script_guard_cache";
const EMIT_INTERVAL: Duration = Duration::from_millis(200);
const FINDINGS_KEEP: usize = 8;
/// In-memory verdicts by body hash / by URL; script hosts with clean counts.
const BODY_CAP: usize = 4096;
const URL_CAP: usize = 8192;
const HOST_CAP: usize = 2048;
/// Persisted (vault) entries: at most this many, most recently used first.
const PERSIST_URLS: usize = 5000;
const PERSIST_BODIES: usize = 2000;
const PERSIST_HOSTS: usize = 1000;
const PERSIST_EVERY: Duration = Duration::from_secs(60);
/// A script host whose scripts were found clean this often is "known": its
/// further new scripts take the post-load path (2) instead of a pre-check.
const KNOWN_AFTER: u32 = 2;
/// Budget of one pre-execution check, measured from the start of our own
/// fetch (there is no queue: when MAX_INFLIGHT is reached the script takes
/// the post-load path). Afterwards: let WebView2 load it + post-load scan.
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
/// At most this many scripts are held back at once.
const MAX_INFLIGHT: usize = 24;
/// Kill switch: this many *network errors* in a row (connect / TLS / proxy
/// failures — not slow sites, not HTTP errors) pause pre-checks for
/// `SUSPEND_FOR`. Post-load scans continue meanwhile.
const TRIP_AFTER: u32 = 10;
const SUSPEND_FOR: Duration = Duration::from_secs(120);
/// Bigger scripts are passed through unscanned.
const MAX_SCRIPT_BYTES: usize = 6 * 1024 * 1024;
/// Pre-checks slower than this are logged with their timings.
const SLOW_LOG_MS: u128 = 1500;
/// Lines of per-script diagnostics per session (the log stays small).
const LOG_LINES: u32 = 40;
/// A tab is reloaded after a post-load detection at most this often.
const RELOAD_EVERY: Duration = Duration::from_secs(30);
/// Pending post-load scans per tab (requests whose response is still due).
const EXPECT_CAP: usize = 512;

type Key = [u8; 16];

/// Truncated SHA-256 (128 bit is plenty for cache keys).
fn key_of(data: &[u8]) -> Key {
    let d = Sha256::digest(data);
    let mut k = [0u8; 16];
    k.copy_from_slice(&d[..16]);
    k
}

fn url_key(url: &str) -> Key {
    key_of(url.split('#').next().unwrap_or(url).as_bytes())
}

/// Hosting platforms where every subdomain belongs to someone else: their
/// reputation is tracked per full host name, not per registrable domain.
const SUBDOMAIN_TENANTS: &[&str] = &[
    "github.io", "netlify.app", "vercel.app", "pages.dev", "workers.dev", "herokuapp.com",
    "firebaseapp.com", "web.app", "glitch.me", "azurewebsites.net", "cloudfront.net",
    "amazonaws.com", "blogspot.com", "appspot.com", "ngrok.io", "ngrok-free.app", "r2.dev",
    "onrender.com", "repl.co", "wixsite.com", "surge.sh", "fly.dev", "azureedge.net",
];
/// Public CDNs that serve anyone's files by path: never "known", so new
/// scripts from them are always checked before they run.
const PATH_TENANTS: &[&str] = &["jsdelivr.net", "unpkg.com", "githubusercontent.com", "statically.io", "gitcdn.link", "rawgit.com", "esm.sh", "skypack.dev"];

/// Reputation key of a script URL's host (registrable domain, or the full
/// host on multi-tenant platforms). None: no reputation (path tenants).
fn host_key(url: &str) -> Option<Key> {
    let h = rules::host_of(url)?;
    let reg = rules::registrable_domain(&h);
    if PATH_TENANTS.contains(&reg.as_str()) {
        return None;
    }
    if SUBDOMAIN_TENANTS.contains(&reg.as_str()) {
        return Some(key_of(h.as_bytes()));
    }
    Some(key_of(reg.as_bytes()))
}

/// Short, per-session salted id of a URL for the plaintext log (never the URL
/// or host itself; the salt keeps ids from being matched against known URLs).
fn log_id(url: &str) -> String {
    static SALT: OnceLock<[u8; 16]> = OnceLock::new();
    let salt = SALT.get_or_init(rand::random::<[u8; 16]>);
    let mut h = Sha256::new();
    h.update(salt);
    h.update(url.as_bytes());
    hex(&h.finalize()[..4])
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    if s.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

/// Few lines per session, so a broken network cannot flood the log.
fn log_limited(msg: impl AsRef<str>) {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    if n < LOG_LINES {
        crate::diag::log(msg);
    } else if n == LOG_LINES {
        crate::diag::log("script guard: further per-script diagnostics suppressed for this session");
    }
}

/// Session counters per path, summarised in the log every SUMMARY_EVERY
/// scripts (helps to see on a user's PC how the guard behaves).
#[derive(Clone, Copy)]
enum Path {
    Cached = 0,
    PostLoad = 1,
    PreCheck = 2,
    PreFallback = 3,
    Unchecked = 4,
}
static PATHS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
const SUMMARY_EVERY: u64 = 250;

fn count_path(p: Path) {
    PATHS[p as usize].fetch_add(1, Ordering::Relaxed);
    if matches!(p, Path::Cached | Path::PostLoad | Path::PreCheck) {
        let n: u64 = PATHS[..3].iter().map(|a| a.load(Ordering::Relaxed)).sum();
        if n.is_multiple_of(SUMMARY_EVERY) {
            let g = |p: Path| PATHS[p as usize].load(Ordering::Relaxed);
            crate::diag::log(format!(
                "script guard: {n} scripts so far: cached {}, post-load {}, pre-checked {} (of which fell back to post-load {}), unchecked {}",
                g(Path::Cached),
                g(Path::PostLoad),
                g(Path::PreCheck),
                g(Path::PreFallback),
                g(Path::Unchecked)
            ));
        }
    }
}

#[derive(Serialize, Clone)]
pub struct FindingOut {
    host: String,
    category: &'static str,
    /// "blocked" or "warn"
    level: &'static str,
    score: u32,
    rule: &'static str,
}

struct Expect {
    page: String,
    pending: u16,
    since: Instant,
}

#[derive(Default)]
struct TabGuard {
    scanned: u32,
    blocked: u32,
    unchecked: u32,
    findings: VecDeque<FindingOut>,
    last_emit: Option<Instant>,
    dirty: bool,
    /// Script URL -> (page URL, pending count): responses whose body is to be
    /// scanned post-load (path 2). Only these are looked at in
    /// WebResourceResponseReceived, so every script is counted exactly once.
    expect: HashMap<String, Expect>,
    reloaded: Option<Instant>,
}

#[derive(Clone, Copy)]
struct CachedVerdict {
    level: Level,
    score: u32,
    category: Option<rules::Category>,
    /// Strongest single rule, shown as a tooltip in the UI.
    rule: &'static str,
}

const CLEAN: CachedVerdict = CachedVerdict { level: Level::Clean, score: 0, category: None, rule: "" };

#[derive(Clone, Copy)]
struct UrlEntry {
    /// Hash of ETag / Last-Modified of the response (0 = none known).
    validator: u64,
    v: CachedVerdict,
    /// Seen in a normal window. Entries only private windows produced are
    /// used for this session but never written to the vault.
    persist: bool,
}

#[derive(Clone, Copy)]
struct BodyEntry {
    v: CachedVerdict,
    persist: bool,
}

/// Bounded map with least-recently-used eviction, O(1) amortised (the
/// order queue may hold stale entries, skipped by generation).
struct Lru<K, V> {
    map: HashMap<K, (V, u64)>,
    order: VecDeque<(K, u64)>,
    gen: u64,
    cap: usize,
}

impl<K: Copy + Eq + Hash, V: Copy> Lru<K, V> {
    fn new(cap: usize) -> Self {
        Lru { map: HashMap::new(), order: VecDeque::new(), gen: 0, cap }
    }
    fn get(&mut self, k: &K) -> Option<V> {
        self.gen += 1;
        let g = self.gen;
        let e = self.map.get_mut(k)?;
        e.1 = g;
        let v = e.0;
        self.order.push_back((*k, g));
        self.tidy();
        Some(v)
    }
    fn put(&mut self, k: K, v: V) {
        self.gen += 1;
        self.map.insert(k, (v, self.gen));
        self.order.push_back((k, self.gen));
        self.tidy();
    }
    /// Insert without touching an existing entry (loading persisted data).
    fn put_if_absent(&mut self, k: K, v: V) {
        if !self.map.contains_key(&k) {
            self.put(k, v);
        }
    }
    fn tidy(&mut self) {
        while self.map.len() > self.cap {
            let Some((k, g)) = self.order.pop_front() else { break };
            if self.map.get(&k).is_some_and(|e| e.1 == g) {
                self.map.remove(&k);
            }
        }
        if self.order.len() > self.cap * 2 + 64 {
            let map = &self.map;
            self.order.retain(|(k, g)| map.get(k).is_some_and(|e| e.1 == *g));
        }
    }
    /// Entries, most recently used first.
    fn recent(&self) -> Vec<(K, V)> {
        let mut v: Vec<(K, V, u64)> = self.map.iter().map(|(k, (v, g))| (*k, *v, *g)).collect();
        v.sort_unstable_by_key(|e| std::cmp::Reverse(e.2));
        v.into_iter().map(|(k, v, _)| (k, v)).collect()
    }
}

struct Caches {
    /// Verdicts by body hash.
    bodies: Lru<Key, BodyEntry>,
    /// Verdicts by script URL.
    urls: Lru<Key, UrlEntry>,
    /// Registrable domain of script hosts -> number of clean scripts seen.
    hosts: Lru<Key, u32>,
    /// Hosts that served something malicious: always pre-checked (session).
    bad_hosts: HashSet<Key>,
}

impl Default for Caches {
    fn default() -> Self {
        Caches {
            bodies: Lru::new(BODY_CAP),
            urls: Lru::new(URL_CAP),
            hosts: Lru::new(HOST_CAP),
            bad_hosts: HashSet::new(),
        }
    }
}

pub struct GuardState {
    enabled: AtomicBool,
    loaded: AtomicBool,
    scanned_total: AtomicU64,
    blocked_total: AtomicU64,
    tabs: Mutex<HashMap<String, TabGuard>>,
    caches: Mutex<Caches>,
    /// Caches changed since the last save to the vault.
    cache_dirty: AtomicBool,
    persist_started: AtomicBool,
    /// Session allowlist of hosts (or full URLs) the user chose to open anyway.
    allow: Mutex<HashSet<String>>,
    client: Mutex<Option<reqwest::Client>>,
    /// Client of private windows: goes through their proxy (DoH), keyed by proxy URL.
    private_client: Mutex<Option<(String, reqwest::Client)>>,
    inflight: std::sync::Arc<tokio::sync::Semaphore>,
    /// consecutive network errors of pre-checks (kill switch)
    net_fails: AtomicU32,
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
            caches: Mutex::new(Caches::default()),
            cache_dirty: AtomicBool::new(false),
            persist_started: AtomicBool::new(false),
            allow: Mutex::new(HashSet::new()),
            client: Mutex::new(None),
            private_client: Mutex::new(None),
            inflight: std::sync::Arc::new(tokio::sync::Semaphore::new(MAX_INFLIGHT)),
            net_fails: AtomicU32::new(0),
            suspended_until: Mutex::new(None),
        }
    }
}

/// One shared client per kind: connection pool, keep-alive, HTTP/2 (ALPN)
/// and TLS session resumption are reused across all script fetches, and
/// gzip / brotli / deflate bodies are decoded by reqwest (the served
/// response drops Content-Encoding / Content-Length accordingly).
fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(4))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(16)
        .tcp_keepalive(Duration::from_secs(30))
        .tcp_nodelay(true)
        .http2_adaptive_window(true)
        .redirect(reqwest::redirect::Policy::limited(5))
}

impl GuardState {
    fn client(&self) -> Option<reqwest::Client> {
        let mut g = self.client.lock().unwrap();
        if g.is_none() {
            *g = client_builder().build().ok();
        }
        g.clone()
    }

    /// Script fetches of private tabs must take the same encrypted path as
    /// the tab itself (never the system resolver). None -> post-load path.
    fn private_client(&self, proxy: Option<String>) -> Option<reqwest::Client> {
        let proxy = proxy?;
        let mut g = self.private_client.lock().unwrap();
        if let Some((p, c)) = g.as_ref() {
            if *p == proxy {
                return Some(c.clone());
            }
        }
        let c = client_builder().proxy(reqwest::Proxy::all(&proxy).ok()?).https_only(true).build().ok()?;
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

/// Vault unlocked: cache the persisted flag, load the known-clean caches and
/// build the HTTP client now (off the main thread) instead of inside the
/// first request handler.
pub fn on_unlock(app: &AppHandle) {
    let st = app.state::<GuardState>();
    st.loaded.store(false, Ordering::Relaxed);
    crate::siteinfo::shield_cache_reset();
    ensure_loaded(app);
    let _ = st.client();
    load_caches(app);
    if !st.persist_started.swap(true, Ordering::Relaxed) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(PERSIST_EVERY).await;
                save_caches(&app).await;
            }
        });
    }
}

/* ---------------------------------------------------------- persistence */

/// Merge the persisted known-clean entries into the in-memory caches.
fn load_caches(app: &AppHandle) {
    let Some(v) = crate::vault::setting_json(app, CACHE_KEY) else { return };
    let st = app.state::<GuardState>();
    let mut c = st.caches.lock().unwrap();
    let (mut nu, mut nb, mut nh) = (0, 0, 0);
    // Stored most-recent first: insert oldest first so LRU order is kept.
    for e in v["u"].as_array().into_iter().flatten().rev() {
        if let (Some(k), Some(val)) = (e[0].as_str().and_then(unhex::<16>), e[1].as_u64()) {
            c.urls.put_if_absent(k, UrlEntry { validator: val, v: CLEAN, persist: true });
            nu += 1;
        }
    }
    for e in v["b"].as_array().into_iter().flatten().rev() {
        if let Some(k) = e.as_str().and_then(unhex::<16>) {
            c.bodies.put_if_absent(k, BodyEntry { v: CLEAN, persist: true });
            nb += 1;
        }
    }
    for e in v["h"].as_array().into_iter().flatten().rev() {
        if let (Some(k), Some(n)) = (e[0].as_str().and_then(unhex::<16>), e[1].as_u64()) {
            c.hosts.put_if_absent(k, n.min(1000) as u32);
            nh += 1;
        }
    }
    crate::diag::log(format!("script guard: loaded known-clean cache ({nu} urls, {nb} bodies, {nh} hosts)"));
}

/// Persist the known-clean part of the caches (bounded) if it changed.
async fn save_caches(app: &AppHandle) {
    let st = app.state::<GuardState>();
    if !crate::vault::is_unlocked(app) || !st.cache_dirty.swap(false, Ordering::Relaxed) {
        return;
    }
    let json = {
        let c = st.caches.lock().unwrap();
        let clean = |v: &CachedVerdict| v.level == Level::Clean;
        let u: Vec<serde_json::Value> = c
            .urls
            .recent()
            .into_iter()
            .filter(|(_, e)| e.persist && clean(&e.v))
            .take(PERSIST_URLS)
            .map(|(k, e)| serde_json::json!([hex(&k), e.validator]))
            .collect();
        let b: Vec<String> =
            c.bodies.recent().into_iter().filter(|(_, e)| e.persist && clean(&e.v)).take(PERSIST_BODIES).map(|(k, _)| hex(&k)).collect();
        let h: Vec<serde_json::Value> = c
            .hosts
            .recent()
            .into_iter()
            .filter(|(k, _)| !c.bad_hosts.contains(k))
            .take(PERSIST_HOSTS)
            .map(|(k, n)| serde_json::json!([hex(&k), n]))
            .collect();
        serde_json::json!({ "v": 1, "u": u, "b": b, "h": h })
    };
    let a = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || crate::vault::set_setting_json(&a, CACHE_KEY, json)).await;
    if !matches!(res, Ok(Ok(()))) {
        st.cache_dirty.store(true, Ordering::Relaxed); // retry next round
    }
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
        let reloaded = t.reloaded;
        *t = TabGuard { reloaded, ..TabGuard::default() };
        snapshot(tab, t)
    };
    emit_raw(app, tab, stats);
}

/// (scanned, blocked) scripts on the current page of a tab (site info popover).
pub fn tab_counts(app: &AppHandle, label: &str) -> (u32, u32) {
    app.state::<GuardState>().tabs.lock().unwrap().get(label).map_or((0, 0), |t| (t.scanned, t.blocked))
}

pub fn forget_tab(app: &AppHandle, tab: &TabRef) {
    app.state::<GuardState>().tabs.lock().unwrap().remove(&tab.label);
}

/// A window closed: drop the stats of all its tabs.
pub fn forget_window(app: &AppHandle, ctx: &crate::winctx::WinCtx) {
    app.state::<GuardState>().tabs.lock().unwrap().retain(|label, _| ctx.tab_id(label).is_none());
}

enum Outcome {
    Clean,
    Warn(String, CachedVerdict),
    Blocked(String, CachedVerdict),
    Unchecked,
}

fn outcome_of(script_url: &str, v: CachedVerdict) -> Outcome {
    let host = rules::host_of(script_url).unwrap_or_default();
    match v.level {
        Level::Clean => Outcome::Clean,
        Level::Suspicious => Outcome::Warn(host, v),
        Level::Malicious => Outcome::Blocked(host, v),
    }
}

/// Count one script result; emits to the UI at most ~5/s per tab.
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
            Outcome::Unchecked => {
                count_path(Path::Unchecked);
                t.unchecked += 1
            }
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

/// The script's response is to be scanned post-load (path 2).
fn expect_post(app: &AppHandle, tab: &TabRef, uri: &str, page: &str) {
    let st = app.state::<GuardState>();
    let mut tabs = st.tabs.lock().unwrap();
    let t = tabs.entry(tab.label.clone()).or_default();
    if t.expect.len() >= EXPECT_CAP && !t.expect.contains_key(uri) {
        // Long-lived single-page app: drop the oldest stale entry (a request
        // that was cancelled or answered from the memory cache).
        if let Some(old) = t.expect.iter().min_by_key(|(_, e)| e.since).map(|(k, _)| k.clone()) {
            t.expect.remove(&old);
        }
    }
    let e = t
        .expect
        .entry(uri.to_string())
        .or_insert_with(|| Expect { page: page.to_string(), pending: 0, since: Instant::now() });
    e.pending = e.pending.saturating_add(1);
    e.since = Instant::now();
}

/// Claim a pending post-load scan; returns the page URL it belongs to.
fn take_expect(app: &AppHandle, tab: &TabRef, uri: &str) -> Option<String> {
    let st = app.state::<GuardState>();
    let mut tabs = st.tabs.lock().unwrap();
    let t = tabs.get_mut(&tab.label)?;
    let e = t.expect.get_mut(uri)?;
    e.pending -= 1;
    let page = e.page.clone();
    if e.pending == 0 {
        t.expect.remove(uri);
    }
    Some(page)
}

/// Kill switch bookkeeping (see TRIP_AFTER). Only network-level failures
/// count; any completed fetch resets the streak.
fn note_net(app: &AppHandle, failed: bool, why: &str) {
    let st = app.state::<GuardState>();
    if !failed {
        st.net_fails.store(0, Ordering::Relaxed);
        return;
    }
    if st.net_fails.fetch_add(1, Ordering::Relaxed) + 1 == TRIP_AFTER {
        *st.suspended_until.lock().unwrap() = Some(Instant::now() + SUSPEND_FOR);
        st.net_fails.store(0, Ordering::Relaxed);
        crate::diag::log(format!(
            "script guard: {TRIP_AFTER} network errors in a row (last: {why}); pre-execution checks paused for {}s, post-load scans continue",
            SUSPEND_FOR.as_secs()
        ));
    }
}

/// Store a fresh verdict for a script URL and update host reputation
/// (private windows: session only, and no reputation gain).
fn remember(app: &AppHandle, tab: &TabRef, uri: &str, validator: u64, v: CachedVerdict) {
    let st = app.state::<GuardState>();
    let persist = tab.private.is_none();
    let mut c = st.caches.lock().unwrap();
    c.urls.put(url_key(uri), UrlEntry { validator, v, persist });
    if let Some(hk) = host_key(uri) {
        match v.level {
            Level::Clean if !persist => {}
            Level::Clean => {
                let n = c.hosts.get(&hk).unwrap_or(0);
                c.hosts.put(hk, n.saturating_add(1));
            }
            Level::Suspicious => {}
            Level::Malicious => {
                c.bad_hosts.insert(hk);
            }
        }
    }
    st.cache_dirty.store(true, Ordering::Relaxed);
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
    if app.state::<GuardState>().allow.lock().unwrap().contains(&allow_key(url)) || crate::siteinfo::shield_off(app, url.as_str()) {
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

fn to_cached(v: &Verdict) -> CachedVerdict {
    let rule = v.findings.iter().max_by_key(|f| f.score).map(|f| f.rule).unwrap_or("");
    CachedVerdict { level: v.level, score: v.score, category: v.category, rule }
}

/// Verdict for a script body, cached by its hash. Hashing + scanning run on
/// the blocking pool (large bundles take a few ms per MB).
async fn verdict_for(
    app: &AppHandle,
    tab: &TabRef,
    body: std::sync::Arc<Vec<u8>>,
    script_url: String,
    page_url: String,
) -> CachedVerdict {
    let app2 = app.clone();
    let persist = tab.private.is_none();
    tauri::async_runtime::spawn_blocking(move || {
        let key = key_of(&body);
        let st = app2.state::<GuardState>();
        {
            let mut c = st.caches.lock().unwrap();
            if let Some(e) = c.bodies.get(&key) {
                if persist && !e.persist {
                    c.bodies.put(key, BodyEntry { v: e.v, persist });
                }
                return e.v;
            }
        }
        let text = String::from_utf8_lossy(&body);
        let v = to_cached(&rules::scan_script(&text, &script_url, &page_url));
        st.caches.lock().unwrap().bodies.put(key, BodyEntry { v, persist });
        st.cache_dirty.store(true, Ordering::Relaxed);
        v
    })
    .await
    .unwrap_or(CLEAN)
}

/// Validator of a response for the URL cache: ETag, else Last-Modified.
/// Content-Length is deliberately not used: it differs between the encoded
/// (WebView2) and decoded (own fetch) view of the same script.
fn validator_of(etag: Option<String>, last_modified: Option<String>) -> u64 {
    let v = match (etag.filter(|s| !s.is_empty()), last_modified.filter(|s| !s.is_empty())) {
        (Some(e), _) => format!("e:{e}"),
        (None, Some(l)) => format!("l:{l}"),
        (None, None) => return 0,
    };
    let k = key_of(v.as_bytes());
    u64::from_le_bytes([k[0], k[1], k[2], k[3], k[4], k[5], k[6], k[7]]).max(1)
}

fn looks_like_text(b: &[u8]) -> bool {
    let s = &b[..b.len().min(4096)];
    let bad = s.iter().filter(|&&c| c < 0x09 || ((0x0e..0x20).contains(&c) && c != 0x1b)).count();
    bad * 100 <= s.len()
}

/// Body as WebView2 handed it to us. It is normally already decoded; a
/// gzip body is decoded here just in case.
fn prepare_body(b: Vec<u8>) -> Result<Vec<u8>, &'static str> {
    use std::io::Read;
    let b = if b.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&b[..])
            .take(MAX_SCRIPT_BYTES as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|_| "undecodable gzip body")?;
        out
    } else {
        b
    };
    if b.len() > MAX_SCRIPT_BYTES {
        return Err("too large");
    }
    if !looks_like_text(&b) {
        return Err("not text (encoded body?)");
    }
    Ok(b)
}

/// Post-load path: scan the body WebView2 received, off the UI thread.
fn post_scan(app: AppHandle, tab: TabRef, uri: String, page: String, validator: u64, body: Result<Vec<u8>, &'static str>) {
    tauri::async_runtime::spawn(async move {
        let started = Instant::now();
        let body = match body.and_then(prepare_body) {
            Ok(b) => b,
            Err(why) => {
                log_limited(format!("script guard: [{}] not checked post-load ({why})", log_id(&uri)));
                record(&app, &tab, &Outcome::Unchecked);
                return;
            }
        };
        let kb = body.len() / 1024;
        let v = verdict_for(&app, &tab, std::sync::Arc::new(body), uri.clone(), page).await;
        let ms = started.elapsed().as_millis();
        if ms >= SLOW_LOG_MS {
            log_limited(format!("script guard: [{}] slow post-load scan {ms} ms ({kb} KB)", log_id(&uri)));
        }
        remember(&app, &tab, &uri, validator, v);
        record(&app, &tab, &outcome_of(&uri, v));
        if v.level == Level::Malicious {
            detected_after_run(&app, &tab, &uri, v);
        }
    });
}

/// A script that already ran turned out malicious: it is now cached as
/// blocked (URL + body hash, host flagged for pre-checks), the finding shows
/// in the shield popover, and the tab is reloaded once so the page comes back
/// without it.
fn detected_after_run(app: &AppHandle, tab: &TabRef, uri: &str, v: CachedVerdict) {
    let st = app.state::<GuardState>();
    let reload = {
        let mut tabs = st.tabs.lock().unwrap();
        let t = tabs.entry(tab.label.clone()).or_default();
        if t.reloaded.is_none_or(|r| r.elapsed() >= RELOAD_EVERY) {
            t.reloaded = Some(Instant::now());
            true
        } else {
            false
        }
    };
    crate::diag::log(format!(
        "script guard: [{}] malicious script detected after it ran ({}, score {}); {}",
        log_id(uri),
        v.category.map(|c| c.code()).unwrap_or("obfuscation"),
        v.score,
        if reload { "tab reloaded, it is blocked from now on" } else { "blocked from now on" }
    ));
    if reload {
        if let Some(w) = app.get_webview(&tab.label) {
            let _ = w.reload();
        }
    }
}

#[derive(Default)]
struct Timing {
    headers: Option<u128>,
    body: Option<u128>,
    bytes: usize,
    version: Option<&'static str>,
}

impl std::fmt::Display for Timing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ms = |v: Option<u128>| v.map(|v| format!("{v} ms")).unwrap_or_else(|| "-".into());
        write!(
            f,
            "headers {}, body {}, {} KB, {}",
            ms(self.headers),
            ms(self.body),
            self.bytes / 1024,
            self.version.unwrap_or("?")
        )
    }
}

/// Short error description without URL / host (privacy of the plaintext log).
fn error_kind(e: &reqwest::Error) -> String {
    let kind = if e.is_timeout() {
        "timeout"
    } else if e.is_connect() {
        "connect error"
    } else if e.is_redirect() {
        "redirect error"
    } else if e.is_body() || e.is_decode() {
        "body error"
    } else {
        "request error"
    };
    let mut s = kind.to_string();
    let mut src = std::error::Error::source(e);
    let mut depth = 0;
    while let Some(c) = src {
        s.push_str(": ");
        s.push_str(&c.to_string());
        src = c.source();
        depth += 1;
        if depth >= 3 {
            break;
        }
    }
    s.chars().take(200).collect()
}

#[cfg(windows)]
pub mod win {
    use super::*;
    use std::sync::Arc;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2Deferral, ICoreWebView2Environment, ICoreWebView2HttpResponseHeaders,
        ICoreWebView2WebResourceRequest, ICoreWebView2WebResourceRequestedEventArgs,
        ICoreWebView2WebResourceResponseReceivedEventArgs, ICoreWebView2_2,
    };
    use webview2_com::{take_pwstr, WebResourceResponseReceivedEventHandler, WebResourceResponseViewGetContentCompletedHandler};
    use windows::core::{Interface, BOOL, HSTRING, PWSTR};
    use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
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
        /// Let WebView2 load the script itself (post-load scan follows).
        PassThrough,
        Serve { status: u16, reason: String, headers: String, body: Arc<Vec<u8>> },
        Block,
    }

    /// Request headers that must not be forwarded to our own fetch.
    /// Accept-Encoding is left to reqwest (gzip/br/deflate, decoded for us).
    const SKIP_REQ: &[&str] = &[
        "host", "accept-encoding", "connection", "content-length", "if-none-match",
        "if-modified-since", "range", "if-range", "upgrade", "te", "proxy-connection",
        "keep-alive", "transfer-encoding",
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

    unsafe fn response_header(h: &ICoreWebView2HttpResponseHeaders, name: &str) -> Option<String> {
        let mut p = PWSTR::null();
        if h.GetHeader(&HSTRING::from(name), &mut p).is_ok() && !p.is_null() {
            Some(take_pwstr(p))
        } else {
            None
        }
    }

    fn same_site(a: &str, b: &str) -> bool {
        let (a, b) = (rules::host_of(a).unwrap_or_default(), rules::host_of(b).unwrap_or_default());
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
    /// Must return fast: short locks only, no waiting, no network here.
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
        if !unsafe { read(|p| req.Method(p)) }.eq_ignore_ascii_case("GET") {
            return Ok(());
        }
        let st = app.state::<GuardState>();
        let (cached, known, bad) = {
            let mut c = st.caches.lock().unwrap();
            let cached = c.urls.get(&url_key(uri));
            let hk = host_key(uri);
            let bad = hk.is_some_and(|k| c.bad_hosts.contains(&k));
            let known = hk.and_then(|k| c.hosts.get(&k)).unwrap_or(0) >= KNOWN_AFTER;
            (cached, known, bad)
        };

        // Big trusted sites: never pre-fetched (own fetch broke some of them),
        // only scanned right after they run.
        let trusted = rules::trusted_site(page) || rules::trusted_site(uri);
        // Path 1: verdict cached.
        if let Some(e) = cached.filter(|e| !(trusted && e.v.level == Level::Malicious)) {
            count_path(Path::Cached);
            if e.v.level == Level::Malicious {
                unsafe {
                    let r = env.CreateWebResourceResponse(None, 403, &HSTRING::from("Blocked by PopBro"), &HSTRING::new())?;
                    args.SetResponse(&r)?;
                }
                record(app, tab, &outcome_of(uri, e.v));
            } else {
                expect_post(app, tab, uri, page); // re-validated post-load
            }
            return Ok(());
        }
        // Path 2: host already served clean scripts -> run now, scan right after.
        if trusted || (known && !bad) {
            count_path(Path::PostLoad);
            expect_post(app, tab, uri, page);
            return Ok(());
        }
        // Kill switch (network broken): no pre-checks, post-load scans only.
        {
            let mut s = st.suspended_until.lock().unwrap();
            match *s {
                Some(until) if Instant::now() < until => {
                    drop(s);
                    count_path(Path::PostLoad);
                    expect_post(app, tab, uri, page);
                    return Ok(());
                }
                Some(_) => *s = None,
                None => {}
            }
        }
        // Path 3: pre-execution check. Full -> post-load instead of unchecked.
        let Ok(permit) = st.inflight.clone().try_acquire_owned() else {
            count_path(Path::PostLoad);
            expect_post(app, tab, uri, page);
            return Ok(());
        };
        let client = match tab.private {
            Some(_) => st.private_client(crate::private_net::reqwest_proxy(app)),
            None => st.client(),
        };
        let Some(client) = client else {
            count_path(Path::PostLoad);
            expect_post(app, tab, uri, page);
            return Ok(());
        };
        count_path(Path::PreCheck);
        let headers = unsafe { request_headers(req) };
        let deferral = unsafe { args.GetDeferral()? };
        let guard = DeferGuard { app: app.clone(), p: Some(Pending { env: env.clone(), args: args.clone(), deferral }) };
        let (app, tab, uri, page) = (app.clone(), tab.clone(), uri.to_string(), page.to_string());
        tauri::async_runtime::spawn(async move {
            let _permit = permit;
            let answer = pre_check(&app, &tab, &client, &uri, &page, headers).await;
            guard.answer(answer);
        });
        Ok(())
    }

    enum Fetched {
        Ok { status: u16, reason: String, headers: String, body: Vec<u8>, validator: u64 },
        /// `net`: a network-level failure (counts towards the kill switch).
        Fail { why: String, net: bool },
    }

    async fn pre_check(
        app: &AppHandle,
        tab: &TabRef,
        client: &reqwest::Client,
        uri: &str,
        page: &str,
        headers: Vec<(String, String)>,
    ) -> Answer {
        let start = Instant::now();
        let (res, t) = fetch(client, uri, page, headers).await;
        match res {
            Fetched::Ok { status, reason, headers, body, validator } => {
                note_net(app, false, "");
                let body = Arc::new(body);
                let scan_start = Instant::now();
                let v = verdict_for(app, tab, body.clone(), uri.to_string(), page.to_string()).await;
                let total = start.elapsed().as_millis();
                if total >= SLOW_LOG_MS {
                    log_limited(format!(
                        "script guard: [{}] slow pre-check {total} ms ({t}, scan {} ms)",
                        log_id(uri),
                        scan_start.elapsed().as_millis()
                    ));
                }
                remember(app, tab, uri, validator, v);
                record(app, tab, &outcome_of(uri, v));
                if v.level == Level::Malicious {
                    Answer::Block
                } else {
                    Answer::Serve { status, reason, headers, body }
                }
            }
            Fetched::Fail { why, net } => {
                count_path(Path::PreFallback);
                if net {
                    note_net(app, true, &why);
                }
                log_limited(format!(
                    "script guard: [{}] pre-check gave up after {} ms: {why} ({t}); post-load scan instead",
                    log_id(uri),
                    start.elapsed().as_millis()
                ));
                // Registered before the deferral completes, so the response
                // WebView2 now fetches itself is scanned right after.
                expect_post(app, tab, uri, page);
                Answer::PassThrough
            }
        }
    }

    /// Our own fetch of the script, within FETCH_TIMEOUT from its start.
    async fn fetch(client: &reqwest::Client, uri: &str, page: &str, headers: Vec<(String, String)>) -> (Fetched, Timing) {
        let start = Instant::now();
        let deadline = tokio::time::Instant::now() + FETCH_TIMEOUT;
        let mut t = Timing::default();
        let fail = |why: String, net: bool| Fetched::Fail { why, net };
        let mut rb = client.get(uri);
        let first_party = same_site(uri, page);
        for (n, v) in headers {
            let ln = n.to_ascii_lowercase();
            // Cookies only to the page's own site (never leak them to third
            // parties); HTTP/2 pseudo headers are never ours to set.
            if SKIP_REQ.contains(&ln.as_str()) || ln.starts_with(':') || (ln == "cookie" && !first_party) {
                continue;
            }
            rb = rb.header(n, v);
        }
        let resp = match tokio::time::timeout_at(deadline, rb.send()).await {
            Err(_) => return (fail("time budget exceeded waiting for response headers".into(), false), t),
            Ok(Err(e)) => {
                // connect / TLS / proxy failures are systemic, others are not
                let net = e.is_connect() || (e.is_timeout() && !e.is_body());
                return (fail(error_kind(&e), net), t);
            }
            Ok(Ok(r)) => r,
        };
        t.headers = Some(start.elapsed().as_millis());
        t.version = Some(match resp.version() {
            reqwest::Version::HTTP_2 => "HTTP/2",
            reqwest::Version::HTTP_3 => "HTTP/3",
            reqwest::Version::HTTP_10 => "HTTP/1.0",
            _ => "HTTP/1.1",
        });
        let status = resp.status();
        if status.as_u16() != 200 {
            // Errors, 204, 206 …: let WebView2 handle them as usual.
            return (fail(format!("HTTP {}", status.as_u16()), false), t);
        }
        if resp.content_length().is_some_and(|l| l as usize > MAX_SCRIPT_BYTES) {
            return (fail("too large".into(), false), t);
        }
        let hv = |n: &str| resp.headers().get(n).and_then(|v| v.to_str().ok()).map(str::to_string);
        let validator = validator_of(hv("etag"), hv("last-modified"));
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
            match tokio::time::timeout_at(deadline, resp.chunk()).await {
                Err(_) => {
                    t.bytes = body.len();
                    return (fail("time budget exceeded reading the body".into(), false), t);
                }
                Ok(Ok(Some(c))) => {
                    body.extend_from_slice(&c);
                    if body.len() > MAX_SCRIPT_BYTES {
                        return (fail("too large".into(), false), t);
                    }
                }
                Ok(Ok(None)) => break,
                Ok(Err(e)) => {
                    t.bytes = body.len();
                    return (fail(error_kind(&e), false), t);
                }
            }
        }
        t.bytes = body.len();
        t.body = Some(start.elapsed().as_millis() - t.headers.unwrap_or(0));
        (Fetched::Ok { status: status.as_u16(), reason, headers: hdrs, body, validator }, t)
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

    /* ------------------------------------------------- post-load (path 2) */

    /// Install the WebResourceResponseReceived hook on a tab webview (UI
    /// thread). It only acts on responses `intercept` registered.
    pub fn hook_responses(app: &AppHandle, tab: &TabRef, core: &ICoreWebView2) -> windows::core::Result<()> {
        unsafe {
            let core2 = core.cast::<ICoreWebView2_2>()?;
            let app = app.clone();
            let tab = tab.clone();
            let handler = WebResourceResponseReceivedEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()) };
                let Ok(req) = args.Request() else { return Ok(()) };
                let uri = read(|p| req.Uri(p));
                let Some(page) = take_expect(&app, &tab, &uri) else { return Ok(()) };
                crate::diag::main_op("WebResourceResponseReceived");
                on_response(&app, &tab, &args, uri, page);
                Ok(())
            }));
            let mut token = 0i64;
            core2.add_WebResourceResponseReceived(&handler, &mut token)?;
        }
        Ok(())
    }

    unsafe fn on_response(
        app: &AppHandle,
        tab: &TabRef,
        args: &ICoreWebView2WebResourceResponseReceivedEventArgs,
        uri: String,
        page: String,
    ) {
        let Ok(resp) = args.Response() else {
            record(app, tab, &Outcome::Unchecked);
            return;
        };
        let mut status = 0i32;
        let _ = resp.StatusCode(&mut status);
        if !(200..300).contains(&status) && status != 304 {
            return; // error responses are not executed: nothing to count
        }
        let validator = resp
            .Headers()
            .map(|h| validator_of(response_header(&h, "ETag"), response_header(&h, "Last-Modified")))
            .unwrap_or(0);
        if validator != 0 {
            let hit = app.state::<GuardState>().caches.lock().unwrap().urls.get(&url_key(&uri));
            if let Some(e) = hit.filter(|e| e.validator == validator) {
                // Unchanged since it was checked: counts as scanned, no work.
                record(app, tab, &outcome_of(&uri, e.v));
                return;
            }
        }
        let id = log_id(&uri);
        let (a, t) = (app.clone(), tab.clone());
        let done = WebResourceResponseViewGetContentCompletedHandler::create(Box::new(move |hr, stream| {
            let body = match (hr.is_ok(), stream) {
                (true, Some(s)) => read_stream(&s),
                (true, None) => Err("no content"),
                (false, _) => Err("content not available"),
            };
            post_scan(a, t, uri, page, validator, body);
            Ok(())
        }));
        if resp.GetContent(&done).is_err() {
            log_limited(format!("script guard: [{id}] not checked post-load (GetContent failed)"));
            record(app, tab, &Outcome::Unchecked);
        }
    }

    /// Copy the response stream (an in-memory stream; a memcpy even for
    /// large bundles) so the scan itself can run off the UI thread.
    fn read_stream(s: &IStream) -> Result<Vec<u8>, &'static str> {
        unsafe {
            let _ = s.Seek(0, STREAM_SEEK_SET, None);
            let mut out = Vec::new();
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let mut n = 0u32;
                let hr = s.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut n));
                if hr.is_err() {
                    return Err("stream read error");
                }
                if n == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..n as usize]);
                if out.len() > MAX_SCRIPT_BYTES {
                    return Err("too large");
                }
            }
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lru_evicts_least_recent() {
        let mut l: Lru<u32, u32> = Lru::new(3);
        l.put(1, 10);
        l.put(2, 20);
        l.put(3, 30);
        assert_eq!(l.get(&1), Some(10)); // 1 is now most recent
        l.put(4, 40); // evicts 2
        assert_eq!(l.get(&2), None);
        assert_eq!(l.get(&1), Some(10));
        assert_eq!(l.recent().first().map(|e| e.0), Some(1));
        for i in 0..1000 {
            l.get(&1);
            l.put(100 + i, i);
        }
        assert!(l.map.len() <= 3);
        assert!(l.order.len() <= 3 * 2 + 64 + 1);
        assert_eq!(l.get(&1), Some(10));
    }

    #[test]
    fn hex_roundtrip() {
        let k = key_of(b"x");
        assert_eq!(unhex::<16>(&hex(&k)), Some(k));
        assert_eq!(unhex::<16>("zz"), None);
    }

    #[test]
    fn validators() {
        assert_eq!(validator_of(None, None), 0);
        assert_eq!(validator_of(Some(String::new()), None), 0);
        let a = validator_of(Some("\"abc\"".into()), Some("x".into()));
        assert_ne!(a, 0);
        assert_eq!(a, validator_of(Some("\"abc\"".into()), None));
        assert_ne!(a, validator_of(None, Some("\"abc\"".into())));
    }

    #[test]
    fn host_reputation_keys() {
        assert_eq!(host_key("https://a.example.com/x.js"), host_key("https://cdn.example.com/y.js"));
        assert_ne!(host_key("https://alice.github.io/x.js"), host_key("https://bob.github.io/x.js"));
        assert_eq!(host_key("https://cdn.jsdelivr.net/npm/x.js"), None);
    }

    #[test]
    fn body_preparation() {
        assert!(prepare_body(b"var a = 1;\n".to_vec()).is_ok());
        assert!(prepare_body(vec![0u8, 1, 2, 3, 4, 5, 6, 7]).is_err());
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, b"console.log(1)").unwrap();
        assert_eq!(prepare_body(gz.finish().unwrap()).unwrap(), b"console.log(1)");
    }
}
