//! Network layer of private windows: a local HTTP proxy (127.0.0.1, random
//! port) that resolves every host name with DNS-over-HTTPS.
//!
//! Why a proxy: WebView2 has no API and no command-line switch to choose a
//! DoH server (Chromium reads its "secure DNS" config only from prefs /
//! enterprise policy; the old `DnsOverHttps` feature params are gone, and the
//! Edge policies are not applied to WebView2). With `--proxy-server` pointing
//! here, Chromium sends `CONNECT host:443` and never resolves the name itself,
//! so the lookup happens in this module, encrypted, at the provider the user
//! picked (Cloudflare / Quad9 / Mullvad), contacted by fixed IP (no plaintext
//! bootstrap lookup) with TLS verified for the provider's host name.
//!
//! The page traffic itself stays end-to-end TLS (we only tunnel bytes). Plain
//! `http://` only passes when the user explicitly allowed it (HTTPS-only mode
//! cancels it before; see private.rs).
//!
//! `PrivateNetwork::proxy` is the hook for an external proxy / Tor later: when
//! set, private webviews use it directly (`--proxy-server=<url>`) and the
//! remote proxy resolves names.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::private_rules::{self as pr, DohProvider, ProxyRequest};

const HEAD_MAX: usize = 32 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const DOH_TIMEOUT: Duration = Duration::from_secs(5);
const CACHE_CAP: usize = 2048;

/// Persisted (encrypted store) network settings of private windows.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrivateNetwork {
    /// "cloudflare" | "quad9" | "mullvad"
    pub doh: String,
    /// Optional external proxy for private windows (`http://` or
    /// `socks5://host:port`), e.g. a local Tor client later. Not exposed in
    /// the UI yet. Applies to newly opened private windows.
    #[serde(default)]
    pub proxy: Option<String>,
}

impl Default for PrivateNetwork {
    fn default() -> Self {
        PrivateNetwork { doh: "cloudflare".into(), proxy: None }
    }
}

impl PrivateNetwork {
    pub fn provider(&self) -> DohProvider {
        DohProvider::from_code(&self.doh).unwrap_or(DohProvider::Cloudflare)
    }
    /// Validated external proxy URL, if any.
    pub fn external_proxy(&self) -> Option<String> {
        let p = self.proxy.as_deref()?.trim();
        let u = tauri::Url::parse(p).ok()?;
        let (host, port) = (u.host_str()?, u.port()?);
        matches!(u.scheme(), "http" | "socks5").then(|| format!("{}://{host}:{port}", u.scheme()))
    }
}

#[derive(Default)]
pub struct NetState {
    port: Mutex<Option<u16>>,
    cache: Mutex<HashMap<String, (Vec<IpAddr>, Instant)>>,
    clients: Mutex<HashMap<&'static str, reqwest::Client>>,
    /// Lookups answered by DoH (shown in the island tooltip).
    pub resolved: std::sync::atomic::AtomicU64,
}

fn current_provider(app: &AppHandle) -> DohProvider {
    crate::private::network(app).provider()
}

fn doh_client(app: &AppHandle, p: DohProvider) -> Option<reqwest::Client> {
    let st = app.state::<NetState>();
    let mut g = st.clients.lock().unwrap();
    if let Some(c) = g.get(p.code()) {
        return Some(c.clone());
    }
    let addrs: Vec<SocketAddr> = p.ips().iter().map(|ip| SocketAddr::new(*ip, 443)).collect();
    let c = reqwest::Client::builder()
        .resolve_to_addrs(p.host(), &addrs)
        .no_proxy()
        .connect_timeout(Duration::from_secs(4))
        .timeout(DOH_TIMEOUT)
        .pool_idle_timeout(Duration::from_secs(60))
        .user_agent("PopBro")
        .build()
        .ok()?;
    g.insert(p.code(), c.clone());
    Some(c)
}

async fn doh_lookup(app: &AppHandle, host: &str, qtype: u16) -> Result<(Vec<IpAddr>, u32), String> {
    let p = current_provider(app);
    let client = doh_client(app, p).ok_or("no DoH client")?;
    let id: u16 = rand::random();
    let q = pr::dns_query(host, qtype, id)?;
    let resp = client
        .get(p.query_url(&q))
        .header("accept", "application/dns-message")
        .send()
        .await
        .map_err(|e| format!("DoH: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("DoH HTTP {}", resp.status()));
    }
    let body = resp.bytes().await.map_err(|e| format!("DoH: {e}"))?;
    pr::dns_parse(&body, id, qtype)
}

/// Resolve via DoH (A, then AAAA), cached by TTL. IP literals pass through.
pub async fn resolve(app: &AppHandle, host: &str) -> Result<Vec<IpAddr>, String> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![ip]);
    }
    let key = format!("{}|{host}", current_provider(app).code());
    let st = app.state::<NetState>();
    if let Some((ips, until)) = st.cache.lock().unwrap().get(&key) {
        if *until > Instant::now() {
            return Ok(ips.clone());
        }
    }
    let (a, aaaa) = futures_util::future::join(doh_lookup(app, host, pr::QTYPE_A), doh_lookup(app, host, pr::QTYPE_AAAA)).await;
    let mut ips = Vec::new();
    let mut ttl = 600;
    let mut err = None;
    for r in [a, aaaa] {
        match r {
            Ok((list, t)) => {
                if !list.is_empty() {
                    ttl = ttl.min(t);
                }
                ips.extend(list);
            }
            Err(e) => err = Some(e),
        }
    }
    if ips.is_empty() {
        return Err(err.unwrap_or_else(|| format!("{host}: not found")));
    }
    st.resolved.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut cache = st.cache.lock().unwrap();
    if cache.len() >= CACHE_CAP {
        cache.clear();
    }
    cache.insert(key, (ips.clone(), Instant::now() + Duration::from_secs(ttl as u64)));
    Ok(ips)
}

/// Port of the local DoH proxy; started on first use.
pub async fn ensure_proxy(app: &AppHandle) -> Result<u16, String> {
    if let Some(p) = *app.state::<NetState>().port.lock().unwrap() {
        return Ok(p);
    }
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    {
        let st = app.state::<NetState>();
        let mut g = st.port.lock().unwrap();
        if let Some(p) = *g {
            return Ok(p); // lost a race: keep the first listener
        }
        *g = Some(port);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            let Ok((sock, peer)) = listener.accept().await else {
                // e.g. out of file handles: back off instead of spinning
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            if !peer.ip().is_loopback() {
                continue;
            }
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = handle(app, sock).await;
            });
        }
    });
    Ok(port)
}

async fn read_head(sock: &mut TcpStream) -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 4096];
    loop {
        let n = tokio::time::timeout(Duration::from_secs(20), sock.read(&mut chunk))
            .await
            .map_err(|_| "head timeout")?
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("closed".into());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = buf.split_off(end + 4);
            return Ok((buf, rest));
        }
        if buf.len() > HEAD_MAX {
            return Err("head too large".into());
        }
    }
}

async fn dial(app: &AppHandle, host: &str, port: u16) -> Result<TcpStream, String> {
    let ips = resolve(app, host).await?;
    let mut last = String::from("no address");
    // IPv4 first: many home connections have broken IPv6 routes.
    let mut ordered: Vec<IpAddr> = ips.iter().copied().filter(IpAddr::is_ipv4).collect();
    ordered.extend(ips.iter().copied().filter(IpAddr::is_ipv6));
    for ip in ordered.into_iter().take(6) {
        if pr::forbidden_destination(&ip) {
            last = format!("{ip} not allowed");
            continue;
        }
        match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(SocketAddr::new(ip, port))).await {
            Ok(Ok(s)) => {
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Ok(Err(e)) => last = e.to_string(),
            Err(_) => last = "timeout".into(),
        }
    }
    Err(last)
}

async fn fail(sock: &mut TcpStream, code: &str) {
    let _ = sock
        .write_all(format!("HTTP/1.1 {code}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes())
        .await;
}

async fn handle(app: AppHandle, mut sock: TcpStream) -> Result<(), String> {
    let _ = sock.set_nodelay(true);
    let (head, rest) = read_head(&mut sock).await?;
    let req = match pr::parse_proxy_request(&head) {
        Ok(r) => r,
        Err(e) => {
            fail(&mut sock, "400 Bad Request").await;
            return Err(e);
        }
    };
    let (host, port) = match &req {
        ProxyRequest::Connect { host, port } | ProxyRequest::Forward { host, port, .. } => (host.clone(), *port),
    };
    let mut remote = match dial(&app, &host, port).await {
        Ok(r) => r,
        Err(e) => {
            fail(&mut sock, "502 Bad Gateway").await;
            return Err(e);
        }
    };
    match req {
        ProxyRequest::Connect { .. } => {
            sock.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await.map_err(|e| e.to_string())?;
        }
        ProxyRequest::Forward { head, .. } => {
            remote.write_all(&head).await.map_err(|e| e.to_string())?;
        }
    }
    if !rest.is_empty() {
        remote.write_all(&rest).await.map_err(|e| e.to_string())?;
    }
    tokio::io::copy_bidirectional(&mut sock, &mut remote).await.map_err(|e| e.to_string())?;
    Ok(())
}

/// WebView2 args of one private window's environment. Same base as normal
/// tabs plus the proxy and a WebRTC policy that keeps UDP from bypassing it
/// (it would otherwise reveal the local / public IP).
pub async fn browser_args(app: &AppHandle, net: &PrivateNetwork) -> Result<(String, &'static str), String> {
    let (proxy, mode) = match net.external_proxy() {
        Some(p) => (p, "proxy"),
        None => (format!("http://127.0.0.1:{}", ensure_proxy(app).await?), "doh"),
    };
    Ok((
        format!(
            "{} --proxy-server={proxy} --force-webrtc-ip-handling-policy=disable_non_proxied_udp",
            crate::TAB_BROWSER_ARGS
        ),
        mode,
    ))
}

/// reqwest proxy URL matching the private webviews (for the script guard's
/// own script fetches), or None when that is not possible (SOCKS upstream:
/// reqwest is built without SOCKS support -> the guard fails open there).
pub fn reqwest_proxy(app: &AppHandle) -> Option<String> {
    let net = crate::private::network(app);
    match net.external_proxy() {
        Some(p) if p.starts_with("http://") => Some(p),
        Some(_) => None,
        None => app.state::<NetState>().port.lock().unwrap().map(|p| format!("http://127.0.0.1:{p}")),
    }
}
