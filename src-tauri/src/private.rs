//! Private windows ("Privates Fenster").
//!
//! * Own Tauri window `private-{n}` with UI webview `pui-{n}` (same trusted
//!   index.html, `?private=1`) and tab webviews `ptab-{n}-{id}`.
//! * Tabs run InPrivate (`incognito`) on a fresh random data dir below
//!   `<data_root>/private/`, i.e. their own WebView2 environment, wiped when
//!   the window closes and on every start. Opening one requires the unlocked
//!   vault (it may copy cookies out of the encrypted profile); locking the
//!   vault closes all private windows.
//! * HTTPS-only: `http://` navigations are upgraded; if the upgrade fails the
//!   UI shows an interstitial ("Unverschlüsselt öffnen" = per-host exception
//!   for this window). Plain-http subresources are blocked (blocker.rs).
//! * Encrypted DNS: all traffic goes through private_net's local proxy, which
//!   resolves names via DNS-over-HTTPS, or (mode "proxy" / "tor") tunnels it
//!   through the user's own proxy or Tor (netchain.rs, tor.rs). Windows
//!   opened in Tor mode are "strict": no WebRTC at all, loopback through the
//!   proxy (refused), no QUIC.
//! * Cookie question: before a tab enters a site (registrable domain) for the
//!   first time in this window, the navigation is held and the UI asks
//!   whether to copy that site's cookies from the normal profile (one way:
//!   normal -> private, never back).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::utils::config::WindowEffectsConfig;
use tauri::webview::WebviewBuilder;
use tauri::window::{Effect, WindowBuilder};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Url, Webview, WebviewUrl};

use crate::private_net::PrivateNetwork;
use crate::private_rules as pr;
use crate::scriptguard_rules::host_of;
use crate::winctx::{TabRef, WinCtx};
use crate::{emit_ui, paths, vault};

const NET_KEY: &str = "private_network";
/// Hidden helper webview on the normal profile, used to read cookies when no
/// normal tab is open.
pub const COOKIE_SOURCE_LABEL: &str = "cookiesrc";

#[derive(Default)]
struct PrivWin {
    dir: PathBuf,
    args: String,
    /// Opened in Tor mode: WebRTC removed, loopback via proxy, no QUIC.
    strict: bool,
    /// "Für dieses Fenster merken": Some(import?) answers all further sites.
    cookie_default: Option<bool>,
    /// site (registrable domain) -> cookies imported?
    decided: HashMap<String, bool>,
    /// Hosts the user opened unencrypted on purpose.
    allow_http: HashSet<String>,
    /// tab -> URL held back until the cookie question is answered.
    pending: HashMap<u32, String>,
    /// tab -> (original http URL, upgraded https URL) of a running upgrade.
    upgraded: HashMap<u32, (String, String)>,
    /// tab -> http URL whose HTTPS upgrade failed (interstitial shown).
    failed: HashMap<u32, String>,
}

#[derive(Default)]
pub struct PrivateState {
    next: AtomicU32,
    wins: Mutex<HashMap<u32, PrivWin>>,
    net: Mutex<Option<PrivateNetwork>>,
    /// One cookie import at a time (the temporary source webview has a fixed label).
    import_lock: tokio::sync::Mutex<()>,
}

fn state(app: &AppHandle) -> &PrivateState {
    app.state::<PrivateState>().inner()
}

/// Current network settings (loaded once from the encrypted store).
pub fn network(app: &AppHandle) -> PrivateNetwork {
    let st = state(app);
    let mut g = st.net.lock().unwrap();
    if g.is_none() {
        let loaded = vault::setting_json(app, NET_KEY)
            .and_then(|v| serde_json::from_value::<PrivateNetwork>(v).ok())
            .map(PrivateNetwork::migrate);
        // only cache what came from the unlocked store
        if vault::is_unlocked(app) {
            *g = Some(loaded.clone().unwrap_or_default());
        }
        return loaded.unwrap_or_default();
    }
    g.clone().unwrap_or_default()
}

fn window_no(label: &str) -> Option<u32> {
    label.strip_prefix("private-")?.parse().ok()
}

fn private_ctx(webview: &Webview) -> Result<WinCtx, String> {
    match WinCtx::from_ui(webview.label()) {
        Some(c) if c.private.is_some() => Ok(c),
        _ => Err("not a private window".into()),
    }
}

fn random_name() -> String {
    let b: [u8; 12] = rand::random();
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Data dir, WebView2 args and incognito flag for a private tab webview.
pub fn webview_profile(app: &AppHandle, n: u32) -> Result<(PathBuf, String, bool), String> {
    let g = state(app).wins.lock().unwrap();
    let w = g.get(&n).ok_or("private window closed")?;
    Ok((w.dir.clone(), w.args.clone(), true))
}

/// Removes WebRTC from every frame of a strict (Tor) window's tabs: peer
/// connections could reach STUN/TURN servers outside Tor.
const NO_WEBRTC_JS: &str = r#"(() => {
  for (const k of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'RTCSessionDescription',
    'RTCIceCandidate', 'RTCRtpSender', 'RTCRtpReceiver', 'RTCRtpTransceiver', 'RTCDtlsTransport', 'RTCIceTransport']) {
    try { Object.defineProperty(window, k, { value: undefined, writable: false, configurable: false }); } catch (e) {}
  }
})();"#;

/// Initialization script for a private tab webview (all frames), if any.
pub fn tab_init_script(app: &AppHandle, n: u32) -> Option<&'static str> {
    let g = state(app).wins.lock().unwrap();
    g.get(&n).filter(|w| w.strict).map(|_| NO_WEBRTC_JS)
}

/// Event to the UI webview of every private window.
pub fn emit_all<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    let ns: Vec<u32> = state(app).wins.lock().unwrap().keys().copied().collect();
    for n in ns {
        emit_ui(app, &WinCtx::private(n).ui, event, payload.clone());
    }
}

/* ------------------------------------------------------------- lifecycle */

#[tauri::command]
pub async fn private_open(app: AppHandle) -> Result<(), String> {
    vault::require_unlocked(&app)?;
    let n = state(&app).next.fetch_add(1, Ordering::SeqCst) + 1;
    let dir = paths::private_root(&app).join(random_name());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let strict = network(&app).mode() == "tor";
    let args = crate::private_net::browser_args(&app, strict).await?;
    state(&app).wins.lock().unwrap().insert(n, PrivWin { dir, args, strict, ..Default::default() });
    if strict {
        let a = app.clone();
        tauri::async_runtime::spawn(async move { crate::tor::ensure(&a).await });
    }

    let build = || -> tauri::Result<()> {
        let window = WindowBuilder::new(&app, format!("private-{n}"))
            .title("PopBro – Privat")
            .inner_size(1180.0, 760.0)
            .min_inner_size(800.0, 500.0)
            .decorations(false)
            .transparent(true)
            .shadow(true)
            .center()
            .effects(WindowEffectsConfig { effects: vec![Effect::Acrylic], ..Default::default() })
            .build()?;
        crate::backdrop::keep_glass(&window);
        let size = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);
        let ui = window.add_child(
            crate::shared_env(WebviewBuilder::new(format!("pui-{n}"), WebviewUrl::App("index.html?private=1".into())), &app)
                .transparent(true)
                .auto_resize(),
            LogicalPosition::new(0.0, 0.0),
            size,
        )?;
        crate::ctxmenu::install(&app, &WinCtx::private(n), None, &ui);
        let _ = window.set_focus();
        Ok(())
    };
    if let Err(e) = build() {
        if let Some(w) = state(&app).wins.lock().unwrap().remove(&n) {
            let _ = crate::vault_crypto::wipe_dir(&w.dir);
        }
        return Err(e.to_string());
    }
    Ok(())
}

/// Window event hook: a private window was destroyed.
pub fn on_window_destroyed(app: &AppHandle, label: &str) {
    let Some(n) = window_no(label) else { return };
    let Some(w) = state(app).wins.lock().unwrap().remove(&n) else { return };
    let ctx = WinCtx::private(n);
    crate::blocker::forget_window(app, &ctx);
    crate::scriptguard::forget_window(app, &ctx);
    // WebView2 processes release their files a moment after the window is gone.
    std::thread::spawn(move || {
        for i in 0..20 {
            std::thread::sleep(Duration::from_millis(if i == 0 { 800 } else { 600 }));
            if crate::vault_crypto::wipe_dir(&w.dir).is_ok() && !w.dir.exists() {
                return;
            }
        }
        crate::diag::log(format!("private: could not wipe {} now; removed on next start", w.dir.display()));
    });
}

/// App start: remove private profiles left behind by a crash.
pub fn wipe_leftovers(app: &AppHandle) {
    let _ = crate::vault_crypto::wipe_dir(&paths::private_root(app));
}

/// App exit: best effort (handles may still be open; next start finishes it).
pub fn wipe_all_now(app: &AppHandle) {
    let dirs: Vec<PathBuf> = state(app).wins.lock().unwrap().drain().map(|(_, w)| w.dir).collect();
    for d in dirs {
        let _ = crate::vault_crypto::wipe_dir(&d);
    }
    let _ = crate::vault_crypto::wipe_dir(&paths::private_root(app));
}

/// Vault lock: every private window goes away.
pub fn close_all(app: &AppHandle) {
    for (label, w) in app.windows() {
        if window_no(&label).is_some() {
            let _ = w.destroy();
        }
    }
}

pub fn forget_tab(app: &AppHandle, tab: &TabRef) {
    let Some(n) = tab.private else { return };
    if let Some(w) = state(app).wins.lock().unwrap().get_mut(&n) {
        w.pending.remove(&tab.id);
        w.upgraded.remove(&tab.id);
        w.failed.remove(&tab.id);
    }
}

/* ------------------------------------------------------------ navigation */

enum Gate {
    Go(Url),
    /// Hold the navigation, ask about cookies.
    Ask { url: String, site: String },
    /// Remembered "import" for this window: copy cookies, then go.
    AutoImport(String),
    /// http that must not be upgraded again (redirect loop back to http).
    Insecure(String),
}

fn gate(app: &AppHandle, n: u32, id: u32, url: &Url) -> Gate {
    if !matches!(url.scheme(), "http" | "https") {
        return Gate::Go(url.clone());
    }
    let st = state(app);
    let mut g = st.wins.lock().unwrap();
    let Some(w) = g.get_mut(&n) else { return Gate::Go(url.clone()) };
    let mut target = url.to_string();
    if url.scheme() == "http" {
        let host = url.host_str().unwrap_or("").to_ascii_lowercase();
        if !w.allow_http.contains(&host) {
            if let Some((_, https)) = w.upgraded.get(&id) {
                // https://host redirected back to http://host: no HTTPS there
                if host_of(https).as_deref() == Some(host.as_str()) {
                    w.upgraded.remove(&id);
                    w.failed.insert(id, target.clone());
                    return Gate::Insecure(target);
                }
            }
            match pr::upgrade_to_https(&target) {
                Some(up) => {
                    w.upgraded.insert(id, (target.clone(), up.clone()));
                    target = up;
                }
                None => return Gate::Insecure(target),
            }
        }
    }
    if let Some(site) = pr::site_of(&target) {
        if !w.decided.contains_key(&site) {
            match w.cookie_default {
                None => {
                    w.pending.insert(id, target.clone());
                    return Gate::Ask { url: target, site };
                }
                Some(true) => {
                    w.decided.insert(site, true);
                    return Gate::AutoImport(target);
                }
                Some(false) => {
                    w.decided.insert(site, false);
                }
            }
        }
    }
    match Url::parse(&target) {
        Ok(u) => Gate::Go(u),
        Err(_) => Gate::Insecure(url.to_string()),
    }
}

fn emit_ask(app: &AppHandle, tab: &TabRef, url: &str, site: &str) {
    emit_ui(
        app,
        &tab.ui,
        "private-cookie-ask",
        serde_json::json!({ "id": tab.id, "url": url, "host": host_of(url).unwrap_or_default(), "site": site }),
    );
}

fn emit_https_failed(app: &AppHandle, tab: &TabRef, http_url: &str) {
    emit_ui(
        app,
        &tab.ui,
        "private-https-failed",
        serde_json::json!({ "id": tab.id, "url": http_url, "host": host_of(http_url).unwrap_or_default() }),
    );
}

/// Load `u` in the tab (creating its webview if needed). Newly created
/// webviews start hidden; the UI shows the right one on "private-tab-ready".
/// Async only: webview creation must never happen on the main thread.
async fn go(app: &AppHandle, ctx: &WinCtx, id: u32, u: Url) -> Result<(), String> {
    {
        let _one = crate::create_lock(app).await;
        match app.get_webview(&ctx.tab_label(id)) {
            Some(wv) => wv.navigate(u).map_err(|e| e.to_string())?,
            None => {
                let wv = crate::create_tab_webview(app, ctx, id, u)?;
                let _ = wv.hide();
            }
        }
    }
    emit_ui(app, &ctx.ui, "private-tab-ready", serde_json::json!({ "id": id }));
    Ok(())
}

/// tab_create / tab_navigate / guard_proceed of a private window.
pub async fn navigate_tab(app: &AppHandle, ctx: &WinCtx, id: u32, u: Url) -> Result<(), String> {
    let n = ctx.private.ok_or("not private")?;
    let tab = ctx.tab(id);
    let g = gate(app, n, id, &u);
    match g {
        Gate::Go(u) => go(app, ctx, id, u).await,
        Gate::Ask { url, site } => {
            emit_ask(app, &tab, &url, &site);
            Ok(())
        }
        Gate::AutoImport(url) => {
            spawn_import_then_go(app, ctx.clone(), id, url);
            Ok(())
        }
        Gate::Insecure(h) => {
            emit_https_failed(app, &tab, &h);
            Ok(())
        }
    }
}

/// on_navigation of a private tab (main thread, inside NavigationStarting).
/// false = cancel (we re-navigate ourselves or wait for the user).
pub fn on_navigation(app: &AppHandle, tab: &TabRef, url: &Url) -> bool {
    // Never create webviews or wait for anything here (main thread).
    let Some(n) = tab.private else { return true };
    match gate(app, n, tab.id, url) {
        Gate::Go(u) if u == *url => true,
        Gate::Go(u) => {
            // upgraded: navigate again once this handler has returned
            let (a, label) = (app.clone(), tab.label.clone());
            let _ = app.run_on_main_thread(move || {
                if let Some(wv) = a.get_webview(&label) {
                    let _ = wv.navigate(u);
                }
            });
            false
        }
        Gate::Ask { url, site } => {
            emit_ask(app, tab, &url, &site);
            false
        }
        Gate::AutoImport(url) => {
            spawn_import_then_go(app, WinCtx::private(n), tab.id, url);
            false
        }
        Gate::Insecure(h) => {
            emit_https_failed(app, tab, &h);
            false
        }
    }
}

/// Mixed-content rule of private tabs: plain-http requests are only allowed
/// to hosts the user opened unencrypted on purpose.
pub fn blocks_insecure(app: &AppHandle, n: u32, uri: &str) -> bool {
    if !pr::is_http(uri) {
        return false;
    }
    let host = host_of(uri).unwrap_or_default();
    let g = state(app).wins.lock().unwrap();
    !g.get(&n).is_some_and(|w| w.allow_http.contains(&host))
}

/// NavigationCompleted of a private tab (Windows hook).
#[cfg_attr(not(windows), allow(dead_code))]
fn nav_completed(app: &AppHandle, tab: &TabRef, success: bool, cancelled: bool, http_status: i32, source: &str) {
    let Some(n) = tab.private else { return };
    let failed = {
        let mut g = state(app).wins.lock().unwrap();
        let Some(w) = g.get_mut(&n) else { return };
        let Some((http, https)) = w.upgraded.get(&tab.id).cloned() else { return };
        let same = source.starts_with("https://") && host_of(source) == host_of(&https);
        if success {
            w.upgraded.remove(&tab.id);
            None
        } else if same && !cancelled && http_status == 0 {
            // no HTTP answer over TLS at all (connect / TLS / proxy error)
            w.upgraded.remove(&tab.id);
            w.failed.insert(tab.id, http.clone());
            Some(http)
        } else {
            None
        }
    };
    if let Some(http) = failed {
        emit_https_failed(app, tab, &http);
    }
}

/* --------------------------------------------------------- cookie import */

fn spawn_import_then_go(app: &AppHandle, ctx: WinCtx, id: u32, url: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let res = import_cookies(&app, &ctx, id, &url).await;
        emit_import_result(&app, &ctx, id, &res);
        if let Ok(u) = Url::parse(&url) {
            if let Err(e) = go(&app, &ctx, id, u).await {
                crate::diag::log(format!("private: navigation failed: {e}"));
            }
        }
    });
}

fn emit_import_result(app: &AppHandle, ctx: &WinCtx, id: u32, res: &Result<usize, String>) {
    let (count, error) = match res {
        Ok(c) => (*c, None),
        Err(e) => (0, Some(e.clone())),
    };
    emit_ui(app, &ctx.ui, "private-cookies-imported", serde_json::json!({ "id": id, "count": count, "error": error }));
}

/// Copy the cookies of `url`'s site from the normal profile into the
/// private tab's profile. Returns how many were copied.
async fn import_cookies(app: &AppHandle, ctx: &WinCtx, id: u32, url: &str) -> Result<usize, String> {
    vault::require_unlocked(app)?;
    let site = pr::site_of(url).ok_or("no site")?;
    let label = ctx.tab_label(id);
    {
        let _one = crate::create_lock(app).await;
        if app.get_webview(&label).is_none() {
            let wv = crate::create_tab_webview(app, ctx, id, Url::parse("about:blank").unwrap())?;
            let _ = wv.hide();
        }
    }
    #[cfg(windows)]
    {
        let _one = state(app).import_lock.lock().await;
        win::copy_cookies(app, url, &site, &label).await
    }
    #[cfg(not(windows))]
    {
        let _ = (site, label);
        Ok(0)
    }
}

#[derive(Serialize)]
pub struct DecideResult {
    imported: usize,
    error: Option<String>,
}

/// Answer of the cookie popup. Imports (if asked) before the page loads.
#[tauri::command]
pub async fn private_cookie_decide(
    app: AppHandle,
    webview: Webview,
    id: u32,
    import: bool,
    remember: bool,
) -> Result<DecideResult, String> {
    let ctx = private_ctx(&webview)?;
    let n = ctx.private.unwrap();
    let url = {
        let mut g = state(&app).wins.lock().unwrap();
        let w = g.get_mut(&n).ok_or("window closed")?;
        let url = w.pending.remove(&id).ok_or("nothing pending")?;
        if let Some(site) = pr::site_of(&url) {
            w.decided.insert(site, import);
        }
        if remember {
            w.cookie_default = Some(import);
        }
        url
    };
    let mut out = DecideResult { imported: 0, error: None };
    if import {
        match import_cookies(&app, &ctx, id, &url).await {
            Ok(c) => out.imported = c,
            Err(e) => out.error = Some(e),
        }
    }
    go(&app, &ctx, id, Url::parse(&url).map_err(|e| e.to_string())?).await?;
    Ok(out)
}

/// Popup dismissed: drop the held navigation; report where the tab is.
#[tauri::command]
pub async fn private_cookie_cancel(app: AppHandle, webview: Webview, id: u32) -> Result<Option<String>, String> {
    let ctx = private_ctx(&webview)?;
    if let Some(w) = state(&app).wins.lock().unwrap().get_mut(&ctx.private.unwrap()) {
        w.pending.remove(&id);
        w.upgraded.remove(&id);
    }
    Ok(current_url(&app, &ctx, id))
}

fn current_url(app: &AppHandle, ctx: &WinCtx, id: u32) -> Option<String> {
    let u = app.get_webview(&ctx.tab_label(id))?.url().ok()?;
    matches!(u.scheme(), "http" | "https").then(|| u.to_string())
}

/* ---------------------------------------------------- HTTPS interstitial */

/// "Unverschlüsselt öffnen": allow plain http for this host in this window.
#[tauri::command]
pub async fn private_https_allow(app: AppHandle, webview: Webview, id: u32) -> Result<(), String> {
    let ctx = private_ctx(&webview)?;
    let url = {
        let mut g = state(&app).wins.lock().unwrap();
        let w = g.get_mut(&ctx.private.unwrap()).ok_or("window closed")?;
        let url = w.failed.remove(&id).ok_or("nothing to allow")?;
        w.allow_http.insert(host_of(&url).unwrap_or_default());
        url
    };
    navigate_tab(&app, &ctx, id, Url::parse(&url).map_err(|e| e.to_string())?).await
}

/// "Zurück": forget the failed upgrade; returns the tab's last real page
/// (None -> the UI shows its start page).
#[tauri::command]
pub async fn private_https_back(app: AppHandle, webview: Webview, id: u32) -> Result<Option<String>, String> {
    let ctx = private_ctx(&webview)?;
    let failed = {
        let mut g = state(&app).wins.lock().unwrap();
        g.get_mut(&ctx.private.unwrap()).and_then(|w| {
            w.upgraded.remove(&id);
            w.failed.remove(&id)
        })
    };
    let cur = current_url(&app, &ctx, id);
    // the webview may sit on the error page of the failed https URL
    let failed_host = failed.as_deref().and_then(host_of);
    Ok(cur.filter(|c| failed_host.is_none() || host_of(c) != failed_host))
}

/* ----------------------------------------------------- status / settings */

#[derive(Serialize)]
pub struct CustomOut {
    kind: crate::netchain::ProxyKind,
    host: String,
    port: u16,
    user: String,
    has_pass: bool,
    display: String,
}

#[derive(Serialize)]
pub struct PrivateStatus {
    /// Current network mode: "doh" | "proxy" | "tor" (applies live)
    mode: &'static str,
    /// This window was opened in Tor mode (strict protections active).
    strict: bool,
    doh: &'static str,
    doh_host: &'static str,
    resolved: u64,
    cookie_default: Option<bool>,
    /// Display form of the own proxy ("socks5://host:port"), if set.
    proxy: Option<String>,
    custom: Option<CustomOut>,
    tor: crate::tor::TorStatus,
}

#[tauri::command]
pub async fn private_status(app: AppHandle, webview: Webview) -> Result<PrivateStatus, String> {
    let ctx = private_ctx(&webview)?;
    let net = network(&app);
    let p = net.provider();
    let g = state(&app).wins.lock().unwrap();
    let w = g.get(&ctx.private.unwrap());
    Ok(PrivateStatus {
        mode: net.mode(),
        strict: w.is_some_and(|w| w.strict),
        doh: p.code(),
        doh_host: p.host(),
        resolved: app.state::<crate::private_net::NetState>().resolved.load(Ordering::Relaxed),
        cookie_default: w.and_then(|w| w.cookie_default),
        proxy: net.custom.as_ref().map(|c| c.display()),
        custom: net.custom.as_ref().map(|c| CustomOut {
            kind: c.kind,
            host: c.host.clone(),
            port: c.port,
            user: c.user.clone(),
            has_pass: !c.pass.is_empty(),
            display: c.display(),
        }),
        tor: crate::tor::status(&app),
    })
}

fn save_network(app: &AppHandle, net: PrivateNetwork) -> Result<(), String> {
    vault::set_setting_json(app, NET_KEY, serde_json::to_value(&net).map_err(|e| e.to_string())?)?;
    *state(app).net.lock().unwrap() = Some(net);
    Ok(())
}

/// Choose the DoH provider (takes effect immediately for all private windows).
#[tauri::command]
pub async fn private_set_doh(app: AppHandle, webview: Webview, provider: String) -> Result<(), String> {
    private_ctx(&webview)?;
    pr::DohProvider::from_code(&provider).ok_or("unknown provider")?;
    let mut net = network(&app);
    net.doh = provider;
    save_network(&app, net)
}

/// Switch the network mode of all private windows (live: the local proxy
/// picks the route per connection; open tunnels are dropped).
#[tauri::command]
pub async fn private_set_mode(app: AppHandle, webview: Webview, mode: String) -> Result<(), String> {
    private_ctx(&webview)?;
    vault::require_unlocked(&app)?;
    let mut net = network(&app);
    match mode.as_str() {
        "doh" | "tor" => {}
        "proxy" => {
            net.custom.as_ref().ok_or("Kein Proxy eingerichtet")?.validate()?;
        }
        _ => return Err("unknown mode".into()),
    }
    net.mode = mode.clone();
    save_network(&app, net)?;
    crate::private_net::new_route(&app);
    if mode == "tor" {
        let a = app.clone();
        tauri::async_runtime::spawn(async move { crate::tor::ensure(&a).await });
    }
    Ok(())
}

#[derive(serde::Deserialize)]
pub struct ProxyInput {
    kind: crate::netchain::ProxyKind,
    host: String,
    port: u16,
    #[serde(default)]
    user: String,
    /// None: keep the stored password
    pass: Option<String>,
}

fn proxy_from_input(app: &AppHandle, i: ProxyInput) -> Result<crate::private_net::CustomProxy, String> {
    let keep = network(app).custom.map(|c| c.pass).unwrap_or_default();
    let c = crate::private_net::CustomProxy {
        kind: i.kind,
        host: i.host.trim().to_string(),
        port: i.port,
        pass: if i.user.trim().is_empty() { String::new() } else { i.pass.unwrap_or(keep) },
        user: i.user.trim().to_string(),
    };
    c.validate()?;
    Ok(c)
}

/// Save the own proxy (credentials go into the encrypted store) and use it.
#[tauri::command]
pub async fn private_set_proxy(app: AppHandle, webview: Webview, proxy: ProxyInput) -> Result<(), String> {
    private_ctx(&webview)?;
    vault::require_unlocked(&app)?;
    let c = proxy_from_input(&app, proxy)?;
    let mut net = network(&app);
    net.custom = Some(c);
    net.mode = "proxy".into();
    save_network(&app, net)?;
    crate::private_net::new_route(&app);
    Ok(())
}

/// "Verbindung testen": the proxy being edited (if given), else the
/// current route. Returns exit IP, country and latency.
#[tauri::command]
pub async fn private_net_test(
    app: AppHandle,
    webview: Webview,
    proxy: Option<ProxyInput>,
) -> Result<crate::private_net::TestResult, String> {
    private_ctx(&webview)?;
    vault::require_unlocked(&app)?;
    let route = match proxy {
        Some(p) => crate::private_net::Route::Upstream(proxy_from_input(&app, p)?.upstream()),
        None => crate::private_net::current_route(&app),
    };
    crate::private_net::test_route(&app, route).await
}

/// "Tor herunterladen" (official Expert Bundle, signature-checked).
#[tauri::command]
pub async fn private_tor_download(app: AppHandle, webview: Webview) -> Result<(), String> {
    private_ctx(&webview)?;
    vault::require_unlocked(&app)?;
    crate::tor::download(&app).await
}

/// Retry detecting / starting Tor.
#[tauri::command]
pub async fn private_tor_start(app: AppHandle, webview: Webview) -> Result<crate::tor::TorStatus, String> {
    private_ctx(&webview)?;
    crate::tor::ensure(&app).await;
    Ok(crate::tor::status(&app))
}

/// "Neue Identität": new SOCKS isolation key (new circuits), open tunnels
/// dropped, NEWNYM via the control port. Ok(true) if Tor confirmed NEWNYM.
#[tauri::command]
pub async fn private_tor_new_identity(app: AppHandle, webview: Webview) -> Result<bool, String> {
    private_ctx(&webview)?;
    if network(&app).mode() != "tor" {
        return Err("Tor ist nicht aktiv".into());
    }
    crate::private_net::new_route(&app);
    Ok(crate::tor::newnym(&app).await.is_ok())
}

/* ---------------------------------------------------------------- Windows */

#[cfg(windows)]
pub mod win {
    use super::*;
    use tauri::webview::PlatformWebview;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Cookie, ICoreWebView2NavigationCompletedEventArgs2, ICoreWebView2_2,
        COREWEBVIEW2_COOKIE_SAME_SITE_KIND, COREWEBVIEW2_WEB_ERROR_STATUS,
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED,
    };
    use webview2_com::{take_pwstr, GetCookiesCompletedHandler, NavigationCompletedEventHandler};
    use windows::core::{Interface, BOOL, HSTRING, PWSTR};

    const COOKIE_TIMEOUT: Duration = Duration::from_secs(5);

    fn read(f: impl FnOnce(&mut PWSTR) -> windows::core::Result<()>) -> String {
        let mut p = PWSTR::null();
        if f(&mut p).is_ok() && !p.is_null() {
            take_pwstr(p)
        } else {
            String::new()
        }
    }

    /// Watch NavigationCompleted to detect failed HTTPS upgrades.
    pub fn hook_navigation(app: &AppHandle, tab: &TabRef, w: &PlatformWebview) -> windows::core::Result<()> {
        let (app, tab) = (app.clone(), tab.clone());
        unsafe {
            let core = w.controller().CoreWebView2()?;
            let handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let mut ok = BOOL(0);
                args.IsSuccess(&mut ok)?;
                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS(0);
                let _ = args.WebErrorStatus(&mut status);
                let mut http = 0i32;
                if let Ok(a2) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                    let _ = a2.HttpStatusCode(&mut http);
                }
                let src = read(|p| sender.Source(p));
                nav_completed(
                    &app,
                    &tab,
                    ok.as_bool(),
                    status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED,
                    http,
                    &src,
                );
                Ok(())
            }));
            let mut token = 0i64;
            core.add_NavigationCompleted(&handler, &mut token)?;
        }
        Ok(())
    }

    unsafe fn to_data(c: &ICoreWebView2Cookie) -> pr::CookieData {
        let mut b = BOOL(0);
        let mut flag = |f: &dyn Fn(*mut BOOL) -> windows::core::Result<()>| -> bool {
            b = BOOL(0);
            f(&mut b).is_ok() && b.as_bool()
        };
        let http_only = flag(&|p| c.IsHttpOnly(p));
        let secure = flag(&|p| c.IsSecure(p));
        let session = flag(&|p| c.IsSession(p));
        let mut expires = -1f64;
        let _ = c.Expires(&mut expires);
        let mut ss = COREWEBVIEW2_COOKIE_SAME_SITE_KIND(pr::SAME_SITE_LAX);
        let _ = c.SameSite(&mut ss);
        pr::CookieData {
            name: read(|p| c.Name(p)),
            value: read(|p| c.Value(p)),
            domain: read(|p| c.Domain(p)),
            path: read(|p| c.Path(p)),
            expires,
            http_only,
            secure,
            same_site: ss.0,
            session,
        }
    }

    /// GetCookies(uri) on one webview, bridged to async.
    async fn get_cookies(src: &Webview, uri: String) -> Result<Vec<pr::CookieData>, String> {
        let (tx, rx) = tokio::sync::oneshot::channel::<Result<Vec<pr::CookieData>, String>>();
        src.with_webview(move |w| {
            let tx = std::sync::Arc::new(Mutex::new(Some(tx)));
            let tx2 = tx.clone();
            let run = || -> windows::core::Result<()> {
                unsafe {
                    let core = w.controller().CoreWebView2()?;
                    let cm = core.cast::<ICoreWebView2_2>()?.CookieManager()?;
                    let handler = GetCookiesCompletedHandler::create(Box::new(move |hr, list| {
                        let res = (|| -> windows::core::Result<Vec<pr::CookieData>> {
                            hr?;
                            let mut out = Vec::new();
                            if let Some(list) = list {
                                let mut n = 0u32;
                                list.Count(&mut n)?;
                                for i in 0..n.min(2000) {
                                    out.push(to_data(&list.GetValueAtIndex(i)?));
                                }
                            }
                            Ok(out)
                        })();
                        if let Some(tx) = tx2.lock().unwrap().take() {
                            let _ = tx.send(res.map_err(|e| e.to_string()));
                        }
                        Ok(())
                    }));
                    cm.GetCookies(&HSTRING::from(uri), &handler)
                }
            };
            if let Err(e) = run() {
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(Err(e.to_string()));
                }
            }
        })
        .map_err(|e| e.to_string())?;
        tokio::time::timeout(COOKIE_TIMEOUT, rx)
            .await
            .map_err(|_| "Zeitüberschreitung beim Lesen der Cookies".to_string())?
            .map_err(|_| "cookie callback dropped".to_string())?
    }

    /// Write cookies into the private webview's (InPrivate) cookie store.
    pub(crate) async fn put_cookies(dst: &Webview, cookies: Vec<pr::CookieData>) -> Result<usize, String> {
        let (tx, rx) = tokio::sync::oneshot::channel::<Result<usize, String>>();
        dst.with_webview(move |w| {
            let run = || -> windows::core::Result<usize> {
                unsafe {
                    let core = w.controller().CoreWebView2()?;
                    let cm = core.cast::<ICoreWebView2_2>()?.CookieManager()?;
                    let mut n = 0;
                    for c in &cookies {
                        let add = || -> windows::core::Result<()> {
                            let ck = cm.CreateCookie(
                                &HSTRING::from(c.name.as_str()),
                                &HSTRING::from(c.value.as_str()),
                                &HSTRING::from(c.domain.as_str()),
                                &HSTRING::from(c.path.as_str()),
                            )?;
                            if !c.session && c.expires > 0.0 {
                                ck.SetExpires(c.expires)?;
                            }
                            ck.SetIsHttpOnly(c.http_only)?;
                            ck.SetIsSecure(c.secure)?;
                            ck.SetSameSite(COREWEBVIEW2_COOKIE_SAME_SITE_KIND(c.same_site))?;
                            cm.AddOrUpdateCookie(&ck)
                        };
                        if add().is_ok() {
                            n += 1;
                        }
                    }
                    Ok(n)
                }
            };
            let _ = tx.send(run().map_err(|e| e.to_string()));
        })
        .map_err(|e| e.to_string())?;
        tokio::time::timeout(COOKIE_TIMEOUT, rx)
            .await
            .map_err(|_| "Zeitüberschreitung beim Schreiben der Cookies".to_string())?
            .map_err(|_| "cookie callback dropped".to_string())?
    }

    /// A webview on the normal profile to read from: any open normal tab,
    /// else a hidden temporary one (closed again afterwards).
    fn cookie_source(app: &AppHandle) -> Result<(Webview, bool), String> {
        let main = WinCtx::main();
        if let Some((_, wv)) = app.webviews().into_iter().find(|(l, _)| main.tab_id(l).is_some()) {
            return Ok((wv, false));
        }
        if let Some(wv) = app.get_webview(COOKIE_SOURCE_LABEL) {
            return Ok((wv, true));
        }
        let window = app.get_window("main").ok_or("main window missing")?;
        let wv = window
            .add_child(
                crate::shared_profile(
                    WebviewBuilder::new(COOKIE_SOURCE_LABEL, WebviewUrl::External(Url::parse("about:blank").unwrap())),
                    app,
                ),
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(1.0, 1.0),
            )
            .map_err(|e| e.to_string())?;
        let _ = wv.hide();
        Ok((wv, true))
    }

    pub async fn copy_cookies(app: &AppHandle, url: &str, site: &str, dst_label: &str) -> Result<usize, String> {
        vault::require_unlocked(app)?;
        let (src, temporary) = cookie_source(app)?;
        let mut all = Vec::new();
        let mut last_err = None;
        for u in pr::cookie_source_urls(url) {
            match get_cookies(&src, u).await {
                Ok(list) => all.extend(list),
                Err(e) => last_err = Some(e),
            }
        }
        if temporary {
            let _ = src.close();
        }
        if all.is_empty() {
            if let Some(e) = last_err {
                return Err(e);
            }
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let list: Vec<_> = pr::dedupe_cookies(all).iter().filter_map(|c| pr::sanitize_cookie(c, site, now)).collect();
        if list.is_empty() {
            return Ok(0);
        }
        let dst = app.get_webview(dst_label).ok_or("private tab closed")?;
        put_cookies(&dst, list).await
    }
}
