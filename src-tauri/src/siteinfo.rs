//! Site info popover (the lock icon in the address bar) and per-site
//! permissions.
//!
//! * TLS certificate: WebView2 only reports certificates on errors
//!   (ServerCertificateErrorDetected). For normal pages the DevTools Protocol
//!   is used: `Network.enable` + `Network.responseReceived` carry
//!   `response.securityDetails` (subject, issuer, validity, protocol, cipher)
//!   of every document. Cached per tab and host; shown as "unavailable" if
//!   nothing arrived.
//! * Cookies of the site: `ICoreWebView2CookieManager::GetCookies`; "delete
//!   site data" removes the cookies of the registrable domain and clears the
//!   origin's storage via `Storage.clearDataForOrigin`.
//! * Permissions: one `PermissionRequested` handler per tab (replaces the
//!   former global-only hook of browsing.rs). Order: per-site decision (vault
//!   setting `site_perms`) > global preference (settings page) > ask. "Ask"
//!   defers the request (`GetDeferral`) and shows a PopBro prompt in the
//!   window's UI; the answer arrives via `permission_answer`, 60 s without an
//!   answer = deny. Private windows never remember anything.
//!
//! All commands are async (sync ones would run on the main thread).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Manager, Webview};

use crate::scriptguard_rules::{host_of, registrable_domain};
use crate::vault;
use crate::winctx::TabRef;

const SITE_PERMS: &str = "site_perms";
const SITES_MAX: usize = 2000;
const HOSTS_PER_TAB: usize = 24;
const PROMPT_TIMEOUT: Duration = Duration::from_secs(60);
const NET_TIMEOUT: Duration = Duration::from_secs(4);

/// Permission ids shared with the UI. "popups" is not a WebView2 permission:
/// it is enforced in the new-window handler.
pub const PERMS: [&str; 6] = ["camera", "microphone", "geolocation", "notifications", "clipboard", "popups"];

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Cert {
    subject: String,
    issuer: String,
    /// seconds since the epoch
    valid_from: i64,
    valid_to: i64,
    protocol: String,
    cipher: String,
    san: Vec<String>,
}

struct Ask {
    ui: String,
    host: String,
    perm: &'static str,
    private: bool,
}

#[derive(Default)]
pub struct SiteState {
    /// tab label -> host -> certificate of that host's document
    certs: Mutex<HashMap<String, HashMap<String, Cert>>>,
    /// tab label -> current URL (as of the last navigation)
    urls: Mutex<HashMap<String, String>>,
    /// open permission prompts
    asks: Mutex<HashMap<u64, Ask>>,
    next: AtomicU64,
}

fn state(app: &AppHandle) -> &SiteState {
    app.state::<SiteState>().inner()
}

/* ------------------------------------------------------------ cert cache */

/// One `Network.responseReceived` event -> (host, certificate) for HTTPS documents.
fn parse_response(json: &str) -> Option<(String, Cert)> {
    let v: Value = serde_json::from_str(json).ok()?;
    if v.get("type")?.as_str()? != "Document" {
        return None;
    }
    let r = v.get("response")?;
    let url = r.get("url")?.as_str()?;
    if !url.starts_with("https://") {
        return None;
    }
    let d = r.get("securityDetails")?;
    let s = |k: &str| d.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let n = |k: &str| d.get(k).and_then(Value::as_f64).unwrap_or(0.0) as i64;
    let san = d
        .get("sanList")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).take(12).map(str::to_string).collect())
        .unwrap_or_default();
    Some((
        host_of(url)?,
        Cert {
            subject: s("subjectName"),
            issuer: s("issuer"),
            valid_from: n("validFrom"),
            valid_to: n("validTo"),
            protocol: s("protocol"),
            cipher: s("cipher"),
            san,
        },
    ))
}

fn store_cert(app: &AppHandle, tab: &TabRef, json: &str) {
    let Some((host, cert)) = parse_response(json) else { return };
    let mut all = state(app).certs.lock().unwrap();
    let m = all.entry(tab.label.clone()).or_default();
    if m.len() >= HOSTS_PER_TAB && !m.contains_key(&host) {
        m.clear();
    }
    m.insert(host, cert);
}

/// Main-frame navigation target of a tab (kept for the popover and the popup rule).
pub fn note_url(app: &AppHandle, tab: &TabRef, url: &str) {
    state(app).urls.lock().unwrap().insert(tab.label.clone(), url.to_string());
}

pub fn forget_tab(app: &AppHandle, tab: &TabRef) {
    let st = state(app);
    st.certs.lock().unwrap().remove(&tab.label);
    st.urls.lock().unwrap().remove(&tab.label);
}

/* ------------------------------------------------------ per-site settings */

fn valid_host(h: &str) -> bool {
    !h.is_empty() && h.len() <= 253 && h.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']' | b'_'))
}

fn site_decision(app: &AppHandle, host: &str, perm: &str) -> Option<String> {
    let v = vault::setting_json(app, SITE_PERMS)?;
    let d = v.get(host)?.get(perm)?.as_str()?;
    matches!(d, "allow" | "block" | "ask").then(|| d.to_string())
}

/// Per-site decision, else the global preference of the settings page.
fn effective(app: &AppHandle, host: &str, perm: &str) -> (String, bool) {
    if let Some(d) = site_decision(app, host, perm) {
        return (d, true);
    }
    let global = match perm {
        "popups" => "allow".to_string(),
        p => crate::browsing::permission_policy(app, &format!("perm_{p}")),
    };
    (global, false)
}

fn set_site_perm(app: &AppHandle, host: &str, perm: &str, value: &str) -> Result<(), String> {
    if !valid_host(host) || !PERMS.contains(&perm) || !matches!(value, "ask" | "allow" | "block") {
        return Err("Ungültige Angabe".into());
    }
    vault::with_store(app, true, |s| {
        let mut all = match s.settings.get(SITE_PERMS) {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        let mut site = match all.get(host) {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        // "ask" is a decision too: it overrides a global "allow" / "block"
        site.insert(perm.to_string(), json!(value));
        if all.contains_key(host) || all.len() < SITES_MAX {
            all.insert(host.to_string(), Value::Object(site));
        }
        s.settings.insert(SITE_PERMS.to_string(), Value::Object(all));
    })
}

/// "popups" = block for the page shown in `tab`: new windows are dropped.
pub fn popups_blocked(app: &AppHandle, tab: &TabRef) -> bool {
    let url = state(app).urls.lock().unwrap().get(&tab.label).cloned();
    url.and_then(|u| host_of(&u)).is_some_and(|h| site_decision(app, &h, "popups").as_deref() == Some("block"))
}

/* ------------------------------------------- per-site protection switch */

/// Hosts with "Schutz für diese Seite aus" (site_perms[host].shield = "off").
/// Read on every web request, so cached; None = not loaded yet.
static SHIELD_OFF: Mutex<Option<HashSet<String>>> = Mutex::new(None);

pub fn shield_cache_reset() {
    *SHIELD_OFF.lock().unwrap() = None;
}

/// Tracker blocker and script guard are turned off for the page `page_url`.
pub fn shield_off(app: &AppHandle, page_url: &str) -> bool {
    let Some(host) = host_of(page_url) else { return false };
    let mut g = SHIELD_OFF.lock().unwrap();
    if g.is_none() {
        let set = vault::with_store(app, false, |s| match s.settings.get(SITE_PERMS) {
            Some(Value::Object(m)) => m
                .iter()
                .filter(|(_, v)| v.get("shield").and_then(Value::as_str) == Some("off"))
                .map(|(k, _)| k.clone())
                .collect::<HashSet<String>>(),
            _ => HashSet::new(),
        });
        match set {
            Ok(set) => *g = Some(set),
            Err(_) => return false, // locked: ask again later
        }
    }
    g.as_ref().is_some_and(|s| s.contains(&host))
}

/// Is the protection turned off for `host`?
#[tauri::command]
pub async fn site_shield_get(app: AppHandle, host: String) -> bool {
    shield_off(&app, &format!("https://{host}/"))
}

/// Turn tracker blocker + script guard off (or back on) for one site.
#[tauri::command]
pub async fn site_shield_set(app: AppHandle, webview: Webview, host: String, off: bool) -> Result<(), String> {
    if crate::ctx_of(&webview)?.private.is_some() {
        return Err("Private Fenster merken keine Entscheidungen".into());
    }
    if !valid_host(&host) {
        return Err("Ungültige Angabe".into());
    }
    let res = vault::with_store(&app, true, |s| {
        let mut all = match s.settings.get(SITE_PERMS) {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        let mut site = match all.get(&host) {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        if off {
            site.insert("shield".into(), json!("off"));
        } else {
            site.remove("shield");
        }
        if site.is_empty() {
            all.remove(&host);
        } else if all.contains_key(&host) || all.len() < SITES_MAX {
            all.insert(host.clone(), Value::Object(site));
        }
        s.settings.insert(SITE_PERMS.to_string(), Value::Object(all));
    });
    shield_cache_reset();
    res
}

/* --------------------------------------------------------------- commands */

#[derive(Serialize)]
pub struct PermOut {
    key: &'static str,
    value: String,
    /// decided for this site (else the global default applies)
    site: bool,
}

#[derive(Serialize)]
pub struct Scripts {
    scanned: u32,
    blocked: u32,
}

#[derive(Serialize)]
pub struct SiteInfo {
    url: String,
    host: String,
    secure: bool,
    cert: Option<Cert>,
    blocked_trackers: u32,
    scripts: Scripts,
    /// None = could not be read
    cookies_count: Option<u32>,
    permissions: Vec<PermOut>,
    /// false in private windows
    can_remember: bool,
}

#[tauri::command]
pub async fn site_info(app: AppHandle, webview: Webview, id: u32, url: Option<String>) -> Result<SiteInfo, String> {
    let ctx = crate::ctx_of(&webview)?;
    let tab = ctx.tab(id);
    let known = state(&app).urls.lock().unwrap().get(&tab.label).cloned();
    let url = known.or(url).unwrap_or_default();
    let host = host_of(&url).unwrap_or_default();
    let cert = state(&app).certs.lock().unwrap().get(&tab.label).and_then(|m| m.get(&host).cloned());
    let (scanned, blocked) = crate::scriptguard::tab_counts(&app, &tab.label);
    let cookies_count = match app.get_webview(&tab.label) {
        Some(wv) if !host.is_empty() => cookies_op(&wv, url.clone(), None).await.ok(),
        _ => None,
    };
    let permissions = PERMS
        .iter()
        .map(|&key| {
            let (value, site) = effective(&app, &host, key);
            PermOut { key, value, site }
        })
        .collect();
    Ok(SiteInfo {
        secure: url.starts_with("https://"),
        url,
        host,
        cert,
        blocked_trackers: crate::blocker::tab_count(&app, &tab.label),
        scripts: Scripts { scanned, blocked },
        cookies_count,
        permissions,
        can_remember: ctx.private.is_none(),
    })
}

#[tauri::command]
pub async fn site_perm_set(app: AppHandle, webview: Webview, host: String, perm: String, value: String) -> Result<(), String> {
    if crate::ctx_of(&webview)?.private.is_some() {
        return Err("Private Fenster merken keine Entscheidungen".into());
    }
    set_site_perm(&app, &host, &perm, &value)
}

/// "Seiten-Einstellungen zurücksetzen": forget all decisions for the site.
#[tauri::command]
pub async fn site_reset(app: AppHandle, webview: Webview, host: String) -> Result<(), String> {
    if crate::ctx_of(&webview)?.private.is_some() {
        return Err("Private Fenster merken keine Entscheidungen".into());
    }
    if !valid_host(&host) {
        return Err("Ungültige Angabe".into());
    }
    let res = vault::with_store(&app, true, |s| {
        if let Some(Value::Object(m)) = s.settings.get_mut(SITE_PERMS) {
            m.remove(&host);
        }
    });
    shield_cache_reset();
    res
}

/// Delete the cookies of the site's registrable domain and clear the
/// storage of its origin, then reload the tab. Returns the deleted cookies.
#[tauri::command]
pub async fn site_clear_data(app: AppHandle, webview: Webview, id: u32, url: Option<String>) -> Result<u32, String> {
    let ctx = crate::ctx_of(&webview)?;
    let tab = ctx.tab(id);
    let known = state(&app).urls.lock().unwrap().get(&tab.label).cloned();
    let url = known.or(url).ok_or("Keine Seite")?;
    let host = host_of(&url).ok_or("Keine Seite")?;
    let parsed = tauri::Url::parse(&url).map_err(|e| e.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Keine Seite".into());
    }
    let wv = app.get_webview(&tab.label).ok_or("Tab nicht gefunden")?;
    let deleted = cookies_op(&wv, String::new(), Some(registrable_domain(&host))).await?;
    let origin = parsed.origin().ascii_serialization();
    let params = json!({ "origin": origin, "storageTypes": "all" }).to_string();
    if let Err(e) = cdp_call(&wv, "Storage.clearDataForOrigin", params).await {
        crate::diag::log(format!("site data: clearDataForOrigin failed: {e}"));
    }
    wv.reload().map_err(|e| e.to_string())?;
    Ok(deleted)
}

/// The user's answer to a permission prompt.
#[tauri::command]
pub async fn permission_answer(app: AppHandle, webview: Webview, request_id: u64, allow: bool, remember: bool) -> Result<(), String> {
    crate::ctx_of(&webview)?;
    let ask = {
        let mut asks = state(&app).asks.lock().unwrap();
        match asks.get(&request_id) {
            Some(a) if a.ui == webview.label() => asks.remove(&request_id),
            _ => None,
        }
    };
    let Some(ask) = ask else { return Ok(()) }; // answered or timed out already
    if remember && !ask.private {
        if let Err(e) = set_site_perm(&app, &ask.host, ask.perm, if allow { "allow" } else { "block" }) {
            crate::diag::log(format!("remembering permission failed: {e}"));
        }
    }
    resolve(&app, request_id, allow);
    Ok(())
}

/// Complete a deferred permission request (on the main thread: the COM
/// objects live there).
fn resolve(app: &AppHandle, id: u64, allow: bool) {
    #[cfg(windows)]
    {
        let _ = app.run_on_main_thread(move || win::complete(id, allow));
    }
    #[cfg(not(windows))]
    {
        let _ = (app, id, allow);
    }
}

/// 60 s without an answer: deny and tell the UI to drop the prompt.
fn expire_later(app: &AppHandle, id: u64) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PROMPT_TIMEOUT).await;
        let ask = state(&app).asks.lock().unwrap().remove(&id);
        if let Some(ask) = ask {
            resolve(&app, id, false);
            crate::emit_ui(&app, &ask.ui, "perm-expired", json!({ "id": id }));
        }
    });
}

/* ------------------------------------------------- WebView2 plumbing */

#[cfg(windows)]
async fn cookies_op(wv: &Webview, uri: String, delete_site: Option<String>) -> Result<u32, String> {
    win::cookies(wv, uri, delete_site).await
}

#[cfg(not(windows))]
async fn cookies_op(_wv: &Webview, _uri: String, _delete_site: Option<String>) -> Result<u32, String> {
    Err("not supported".into())
}

#[cfg(windows)]
async fn cdp_call(wv: &Webview, method: &'static str, params: String) -> Result<(), String> {
    win::cdp(wv, method, params).await
}

#[cfg(not(windows))]
async fn cdp_call(_wv: &Webview, _method: &'static str, _params: String) -> Result<(), String> {
    Err("not supported".into())
}

/// New tab webview: permission handler + certificate capture.
pub fn install(app: &AppHandle, tab: &TabRef, webview: &Webview) {
    #[cfg(windows)]
    {
        let app = app.clone();
        let tab = tab.clone();
        let res = webview.with_webview(move |w| {
            if let Err(e) = win::hook(&app, &tab, &w) {
                crate::diag::log(format!("site info: hook failed for {}: {e}", tab.label));
            }
        });
        if let Err(e) = res {
            crate::diag::log(format!("site info: with_webview failed: {e}"));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, tab, webview);
    }
}

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use tauri::webview::PlatformWebview;
    use tauri::{AppHandle, Webview};
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{
        take_pwstr, CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
        GetCookiesCompletedHandler, PermissionRequestedEventHandler,
    };
    use windows::core::{w, Interface, HSTRING, PWSTR};

    use super::*;

    thread_local! {
        /// Deferred requests (COM objects: main thread only).
        static PENDING: RefCell<HashMap<u64, (ICoreWebView2PermissionRequestedEventArgs, ICoreWebView2Deferral)>> =
            RefCell::new(HashMap::new());
    }

    pub fn complete(id: u64, allow: bool) {
        PENDING.with(|p| {
            if let Some((args, deferral)) = p.borrow_mut().remove(&id) {
                unsafe {
                    let _ = args.SetState(if allow { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY });
                    let _ = deferral.Complete();
                }
            }
        });
    }

    pub fn hook(app: &AppHandle, tab: &TabRef, w: &PlatformWebview) -> windows::core::Result<()> {
        unsafe {
            let core = w.controller().CoreWebView2()?;
            hook_permissions(app, tab, &core)?;
            if let Err(e) = hook_certs(app, tab, &core) {
                crate::diag::log(format!("site info: certificate capture unavailable for {}: {e}", tab.label));
            }
        }
        Ok(())
    }

    unsafe fn hook_permissions(app: &AppHandle, tab: &TabRef, core: &ICoreWebView2) -> windows::core::Result<()> {
        let app = app.clone();
        let tab = tab.clone();
        let handler = PermissionRequestedEventHandler::create(Box::new(move |_sender, args| {
            crate::diag::main_op("PermissionRequested");
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
            args.PermissionKind(&mut kind)?;
            let perm: &'static str = match kind {
                COREWEBVIEW2_PERMISSION_KIND_CAMERA => "camera",
                COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "microphone",
                COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "geolocation",
                COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "notifications",
                COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "clipboard",
                _ => return Ok(()), // everything else: WebView2's default
            };
            let mut uri = PWSTR::null();
            args.Uri(&mut uri)?;
            let uri = if uri.is_null() { String::new() } else { take_pwstr(uri) };
            let host = host_of(&uri).unwrap_or_default();
            match effective(&app, &host, perm).0.as_str() {
                "allow" => return args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW),
                "block" => return args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY),
                _ => {}
            }
            // Ask: hold the request and let the window's UI decide.
            let deferral = args.GetDeferral()?;
            let st = state(&app);
            let id = st.next.fetch_add(1, Ordering::Relaxed) + 1;
            PENDING.with(|p| p.borrow_mut().insert(id, (args.clone(), deferral)));
            st.asks.lock().unwrap().insert(id, Ask { ui: tab.ui.clone(), host: host.clone(), perm, private: tab.private.is_some() });
            crate::emit_ui(
                &app,
                &tab.ui,
                "perm-request",
                json!({ "id": id, "tab": tab.id, "host": host, "perm": perm, "remember": tab.private.is_none() }),
            );
            expire_later(&app, id);
            Ok(())
        }));
        let mut token = 0i64;
        core.add_PermissionRequested(&handler, &mut token)
    }

    unsafe fn hook_certs(app: &AppHandle, tab: &TabRef, core: &ICoreWebView2) -> windows::core::Result<()> {
        let receiver = core.GetDevToolsProtocolEventReceiver(w!("Network.responseReceived"))?;
        let (app, tab) = (app.clone(), tab.clone());
        let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else { return Ok(()) };
            let mut p = PWSTR::null();
            args.ParameterObjectAsJson(&mut p)?;
            if !p.is_null() {
                store_cert(&app, &tab, &take_pwstr(p));
            }
            Ok(())
        }));
        let mut token = 0i64;
        receiver.add_DevToolsProtocolEventReceived(&handler, &mut token)?;
        // The receiver must outlive the tab's webview: keep it (one small COM object per tab).
        std::mem::forget(receiver);
        // Small buffers: only the headers' security details are of interest.
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_hr, _json| Ok(())));
        core.CallDevToolsProtocolMethod(
            w!("Network.enable"),
            w!(r#"{"maxTotalBufferSize":65536,"maxResourceBufferSize":16384}"#),
            &done,
        )
    }

    type Done<T> = Arc<Mutex<Option<tokio::sync::oneshot::Sender<Result<T, String>>>>>;

    fn finish<T>(tx: &Done<T>, r: Result<T, String>) {
        if let Some(tx) = tx.lock().unwrap().take() {
            let _ = tx.send(r);
        }
    }

    async fn wait<T>(rx: tokio::sync::oneshot::Receiver<Result<T, String>>) -> Result<T, String> {
        match tokio::time::timeout(NET_TIMEOUT, rx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => Err("callback dropped".into()),
            Err(_) => Err("timeout".into()),
        }
    }

    /// Count the cookies sent to `uri` (empty `uri` = all of the profile) or,
    /// with `delete_site`, delete those of that registrable domain.
    pub async fn cookies(wv: &Webview, uri: String, delete_site: Option<String>) -> Result<u32, String> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let tx: Done<u32> = Arc::new(Mutex::new(Some(tx)));
        let tx_outer = tx.clone();
        wv.with_webview(move |w| {
            let tx2 = tx.clone();
            let run = move || -> windows::core::Result<()> {
                unsafe {
                    let core = w.controller().CoreWebView2()?;
                    let mgr = core.cast::<ICoreWebView2_2>()?.CookieManager()?;
                    let mgr2 = mgr.clone();
                    let handler = GetCookiesCompletedHandler::create(Box::new(move |hr, list| {
                        let r = (|| -> windows::core::Result<u32> {
                            hr?;
                            let Some(list) = list else { return Ok(0) };
                            let mut n = 0u32;
                            list.Count(&mut n)?;
                            let mut hits = 0;
                            for i in 0..n {
                                let c = list.GetValueAtIndex(i)?;
                                let Some(site) = &delete_site else {
                                    hits += 1;
                                    continue;
                                };
                                let mut p = PWSTR::null();
                                c.Domain(&mut p)?;
                                let d = take_pwstr(p).trim_start_matches('.').to_ascii_lowercase();
                                if d == *site || d.ends_with(&format!(".{site}")) {
                                    mgr2.DeleteCookie(&c)?;
                                    hits += 1;
                                }
                            }
                            Ok(hits)
                        })();
                        finish(&tx2, r.map_err(|e| e.to_string()));
                        Ok(())
                    }));
                    mgr.GetCookies(&HSTRING::from(uri), &handler)
                }
            };
            if let Err(e) = run() {
                finish(&tx, Err(e.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
        let r = wait(rx).await;
        finish(&tx_outer, Err("done".into()));
        r
    }

    pub async fn cdp(wv: &Webview, method: &'static str, params: String) -> Result<(), String> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let tx: Done<()> = Arc::new(Mutex::new(Some(tx)));
        let tx_outer = tx.clone();
        wv.with_webview(move |w| {
            let tx2 = tx.clone();
            let run = move || -> windows::core::Result<()> {
                unsafe {
                    let core = w.controller().CoreWebView2()?;
                    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, _json| {
                        finish(&tx2, hr.map_err(|e| e.to_string()));
                        Ok(())
                    }));
                    core.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params), &handler)
                }
            };
            if let Err(e) = run() {
                finish(&tx, Err(e.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
        let r = wait(rx).await;
        finish(&tx_outer, Err("done".into()));
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_document_response() {
        let j = r#"{"requestId":"1","type":"Document","response":{"url":"https://de.wikipedia.org/wiki/X","status":200,
            "securityDetails":{"protocol":"TLS 1.3","cipher":"AES_128_GCM","subjectName":"*.wikipedia.org","sanList":["*.wikipedia.org","wikipedia.org"],
            "issuer":"DigiCert TLS Hybrid ECC SHA384 2020 CA1","validFrom":1700000000,"validTo":1731536000.0}}}"#;
        let (host, c) = parse_response(j).unwrap();
        assert_eq!(host, "de.wikipedia.org");
        assert_eq!(c.issuer, "DigiCert TLS Hybrid ECC SHA384 2020 CA1");
        assert_eq!(c.valid_to, 1731536000);
        assert_eq!(c.san.len(), 2);
    }

    #[test]
    fn ignores_other_responses() {
        assert!(parse_response(r#"{"type":"Script","response":{"url":"https://a.b/x.js","securityDetails":{}}}"#).is_none());
        assert!(parse_response(r#"{"type":"Document","response":{"url":"http://a.b/"}}"#).is_none());
        assert!(parse_response("nonsense").is_none());
    }

    #[test]
    fn host_validation() {
        assert!(valid_host("de.wikipedia.org"));
        assert!(valid_host("[::1]"));
        assert!(!valid_host(""));
        assert!(!valid_host("a b"));
        assert!(!valid_host("a/b"));
    }
}
