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
//! Upstream modes (netchain.rs): with "Eigener Proxy" or "Tor" the local
//! proxy stays Chromium's only proxy but opens every tunnel through the
//! user's HTTP / SOCKS5 proxy (with auth) or Tor's SOCKS port; host names
//! then go to the upstream unresolved (no DoH, no local lookup). The route
//! is chosen per connection, so switching mode applies live; open tunnels
//! are dropped on a switch (and on "Neue Identität"). Tor / proxy not
//! reachable -> the connection fails (never falls back to direct).

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tokio::net::{TcpListener, TcpStream};

use crate::netchain::{self, ProxyKind, Upstream};
use crate::private_rules::{self as pr, DohProvider};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const DOH_TIMEOUT: Duration = Duration::from_secs(5);
const CACHE_CAP: usize = 2048;

/// User's own upstream proxy ("Eigener Proxy"); stored in the encrypted
/// vault store together with its credentials.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomProxy {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub pass: String,
}

impl CustomProxy {
    pub fn validate(&self) -> Result<(), String> {
        if !netchain::valid_host(self.host.trim()) {
            return Err("Ungültiger Proxy-Host".into());
        }
        if self.port == 0 {
            return Err("Ungültiger Port".into());
        }
        if self.user.len() > 255 || self.pass.len() > 255 {
            return Err("Benutzername/Passwort zu lang".into());
        }
        if self.kind == ProxyKind::Socks5 && self.user.is_empty() && !self.pass.is_empty() {
            return Err("Passwort ohne Benutzername".into());
        }
        Ok(())
    }

    pub fn upstream(&self) -> Upstream {
        Upstream {
            kind: self.kind,
            host: self.host.trim().trim_start_matches('[').trim_end_matches(']').to_string(),
            port: self.port,
            auth: (!self.user.is_empty()).then(|| (self.user.clone(), self.pass.clone())),
        }
    }

    /// "socks5://host:port" for display (never the credentials).
    pub fn display(&self) -> String {
        let s = match self.kind {
            ProxyKind::Http => "http",
            ProxyKind::Socks5 => "socks5",
        };
        format!("{s}://{}", self.upstream().addr())
    }
}

/// Persisted (encrypted store) network settings of private windows.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrivateNetwork {
    /// "cloudflare" | "quad9" | "mullvad"
    pub doh: String,
    /// "doh" (direct + DoH) | "proxy" (own proxy) | "tor"
    #[serde(default = "mode_doh")]
    pub mode: String,
    #[serde(default)]
    pub custom: Option<CustomProxy>,
    /// Old field (`http://` / `socks5://host:port`), migrated into `custom`.
    #[serde(default, skip_serializing)]
    proxy: Option<String>,
}

fn mode_doh() -> String {
    "doh".into()
}

impl Default for PrivateNetwork {
    fn default() -> Self {
        PrivateNetwork { doh: "cloudflare".into(), mode: mode_doh(), custom: None, proxy: None }
    }
}

impl PrivateNetwork {
    pub fn provider(&self) -> DohProvider {
        DohProvider::from_code(&self.doh).unwrap_or(DohProvider::Cloudflare)
    }

    pub fn mode(&self) -> &'static str {
        match self.mode.as_str() {
            "proxy" => "proxy",
            "tor" => "tor",
            _ => "doh",
        }
    }

    /// Take over the old `proxy` URL field.
    pub fn migrate(mut self) -> Self {
        if let Some(p) = self.proxy.take() {
            if self.custom.is_none() {
                if let Ok(u) = tauri::Url::parse(p.trim()) {
                    let kind = match u.scheme() {
                        "http" => Some(ProxyKind::Http),
                        "socks5" => Some(ProxyKind::Socks5),
                        _ => None,
                    };
                    if let (Some(kind), Some(host), Some(port)) = (kind, u.host_str(), u.port()) {
                        self.custom =
                            Some(CustomProxy { kind, host: host.to_string(), port, user: String::new(), pass: String::new() });
                        self.mode = "proxy".into();
                    }
                }
            }
        }
        self
    }
}

pub struct NetState {
    port: Mutex<Option<u16>>,
    cache: Mutex<HashMap<String, (Vec<IpAddr>, Instant)>>,
    clients: Mutex<HashMap<&'static str, reqwest::Client>>,
    /// Lookups answered by DoH (shown in the island tooltip).
    pub resolved: std::sync::atomic::AtomicU64,
    /// Route generation: bumped on mode switch / new identity; open tunnels
    /// end, and it is Tor's SOCKS isolation key.
    gen: tokio::sync::watch::Sender<u64>,
}

impl Default for NetState {
    fn default() -> Self {
        NetState {
            port: Mutex::new(None),
            cache: Mutex::new(HashMap::new()),
            clients: Mutex::new(HashMap::new()),
            resolved: Default::default(),
            gen: tokio::sync::watch::channel(rand::random::<u32>() as u64).0,
        }
    }
}

/// Where the local proxy sends a connection.
#[derive(Clone, Debug)]
pub enum Route {
    /// DoH lookup, then a direct TCP connection.
    Direct,
    Upstream(Upstream),
    /// Mode needs an upstream that is not there: fail closed.
    Blocked(String),
}

/// Drop open tunnels and start a new route generation (mode switch,
/// Tor became ready, "Neue Identität").
pub fn new_route(app: &AppHandle) {
    app.state::<NetState>().gen.send_modify(|g| *g = g.wrapping_add(1));
}

pub fn current_route(app: &AppHandle) -> Route {
    let net = crate::private::network(app);
    match net.mode() {
        "proxy" => match net.custom.as_ref().filter(|c| c.validate().is_ok()) {
            Some(c) => Route::Upstream(c.upstream()),
            None => Route::Blocked("Kein Proxy eingerichtet".into()),
        },
        "tor" => {
            let gen = *app.state::<NetState>().gen.borrow();
            match crate::tor::upstream(app, gen) {
                Some(u) => Route::Upstream(u),
                None => Route::Blocked("Tor ist nicht verbunden".into()),
            }
        }
        _ => Route::Direct,
    }
}

async fn dial_route(app: &AppHandle, route: &Route, host: &str, port: u16) -> Result<TcpStream, String> {
    match route {
        Route::Direct => dial(app, host, port).await,
        Route::Upstream(up) => netchain::connect(up, host, port).await,
        Route::Blocked(why) => Err(why.clone()),
    }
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
                let _ = serve(app, sock).await;
            });
        }
    });
    Ok(port)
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

/// One client connection: the route is fixed when it arrives; a new
/// route generation ends the tunnel.
async fn serve(app: AppHandle, sock: TcpStream) -> Result<(), String> {
    let route = current_route(&app);
    let mut rx = app.state::<NetState>().gen.subscribe();
    rx.mark_unchanged();
    let cancel = async move {
        let _ = rx.changed().await;
    };
    let a = app.clone();
    netchain::serve_client(sock, move |host, port| async move { dial_route(&a, &route, &host, port).await }, cancel).await
}

/// WebView2 args of one private window's environment. Same base as normal
/// tabs plus the local proxy and a WebRTC policy that keeps UDP from
/// bypassing it (it would otherwise reveal the local / public IP).
/// `strict` (Tor): loopback goes through the proxy too (which refuses it:
/// no probing of local services) and QUIC is off.
pub async fn browser_args(app: &AppHandle, strict: bool) -> Result<String, String> {
    let port = ensure_proxy(app).await?;
    let mut a = format!(
        "{} --proxy-server=http://127.0.0.1:{port} --force-webrtc-ip-handling-policy=disable_non_proxied_udp",
        crate::TAB_BROWSER_ARGS
    );
    if strict {
        a.push_str(" --proxy-bypass-list=<-loopback> --disable-quic");
    }
    Ok(a)
}

/// reqwest proxy URL matching the private webviews (for the script guard's
/// own script fetches): always PopBro's local proxy, i.e. the same route.
pub fn reqwest_proxy(app: &AppHandle) -> Option<String> {
    app.state::<NetState>().port.lock().unwrap().map(|p| format!("http://127.0.0.1:{p}"))
}

/* --------------------------------------------------------- connection test */

#[derive(Serialize)]
pub struct TestResult {
    pub ip: String,
    pub loc: String,
    pub ms: u64,
    pub route: &'static str,
}

pub const TEST_URL: &str = "https://www.cloudflare.com/cdn-cgi/trace";

/// "Verbindung testen": fetch TEST_URL through a throwaway local proxy
/// that uses `route` (the full chain a private tab would use). Reports
/// the exit IP as the site sees it and the round-trip time.
pub async fn test_route(app: &AppHandle, route: Route) -> Result<TestResult, String> {
    if let Route::Blocked(why) = &route {
        return Err(why.clone());
    }
    let kind = match &route {
        Route::Direct => "doh",
        _ => "upstream",
    };
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let a = app.clone();
    let server = tauri::async_runtime::spawn(async move {
        while let Ok((sock, peer)) = listener.accept().await {
            if !peer.ip().is_loopback() {
                continue;
            }
            let (a, route) = (a.clone(), route.clone());
            tauri::async_runtime::spawn(async move {
                let _ = netchain::serve_client(
                    sock,
                    move |h, p| async move { dial_route(&a, &route, &h, p).await },
                    tokio::time::sleep(Duration::from_secs(40)),
                )
                .await;
            });
        }
    });
    let res = async {
        let client = reqwest::Client::builder()
            .proxy(reqwest::Proxy::all(format!("http://127.0.0.1:{port}")).map_err(|e| e.to_string())?)
            .timeout(Duration::from_secs(30))
            .user_agent("PopBro")
            .build()
            .map_err(|e| e.to_string())?;
        let t0 = Instant::now();
        let r = client.get(TEST_URL).send().await.map_err(|e| {
            let mut s = e.to_string();
            let mut src = std::error::Error::source(&e);
            while let Some(x) = src {
                s = x.to_string();
                src = x.source();
            }
            s
        })?;
        let ms = t0.elapsed().as_millis() as u64;
        let body = r.text().await.map_err(|e| e.to_string())?;
        let (ip, loc) = netchain::parse_trace(&body).ok_or("unerwartete Antwort")?;
        Ok(TestResult { ip, loc, ms, route: kind })
    }
    .await;
    server.abort();
    res
}
