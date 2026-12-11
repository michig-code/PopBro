//! Upstream proxy chaining for private windows (pure, no tauri).
//!
//! PopBro's local proxy (private_net.rs) stays the only proxy Chromium sees.
//! In "Eigener Proxy" / "Tor" mode it opens each tunnel through an upstream:
//!
//! * SOCKS5 (RFC 1928) with optional user/password (RFC 1929), always with
//!   domain addressing, so the upstream resolves names (no local DNS leak).
//!   Tor's `IsolateSOCKSAuth` (default on) is used for circuit isolation: a
//!   new "isolation key" as SOCKS user name means new circuits.
//! * HTTP `CONNECT host:port` with `Proxy-Authorization: Basic`.
//!
//! Message encoding / parsing is plain functions (unit-tested); the async
//! handshakes work on any tokio stream.

use std::net::IpAddr;
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(20);
const HTTP_HEAD_MAX: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyKind {
    Http,
    Socks5,
}

/// One upstream proxy (user's own proxy or a Tor SOCKS port).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upstream {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    /// (user, password); for Tor: the isolation key.
    pub auth: Option<(String, String)>,
}

impl Upstream {
    pub fn addr(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

/// Validate a user-entered proxy host (name or IP literal, no scheme/path).
pub fn valid_host(h: &str) -> bool {
    let h = h.trim_start_matches('[').trim_end_matches(']');
    if h.is_empty() || h.len() > 253 {
        return false;
    }
    if h.parse::<IpAddr>().is_ok() {
        return true;
    }
    h.split('.').all(|l| {
        !l.is_empty() && l.len() <= 63 && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

/* ------------------------------------------------------------------ SOCKS5 */

pub const SOCKS_VER: u8 = 5;
pub const METHOD_NONE: u8 = 0x00;
pub const METHOD_USERPASS: u8 = 0x02;
pub const METHOD_REJECT: u8 = 0xff;

/// Client greeting: offer exactly one method (no-auth, or user/pass).
pub fn socks5_greeting(with_auth: bool) -> [u8; 3] {
    [SOCKS_VER, 1, if with_auth { METHOD_USERPASS } else { METHOD_NONE }]
}

/// Server's method choice.
pub fn socks5_parse_method(reply: [u8; 2], with_auth: bool) -> Result<u8, String> {
    if reply[0] != SOCKS_VER {
        return Err("SOCKS5: kein SOCKS5-Server".into());
    }
    let want = if with_auth { METHOD_USERPASS } else { METHOD_NONE };
    match reply[1] {
        m if m == want => Ok(m),
        METHOD_REJECT if !with_auth => Err("SOCKS5: Proxy verlangt Anmeldung".into()),
        METHOD_REJECT => Err("SOCKS5: Anmeldeverfahren abgelehnt".into()),
        m => Err(format!("SOCKS5: unerwartete Methode {m:#x}")),
    }
}

/// RFC 1929 sub-negotiation.
pub fn socks5_auth_request(user: &str, pass: &str) -> Result<Vec<u8>, String> {
    let (u, p) = (user.as_bytes(), pass.as_bytes());
    if u.is_empty() || u.len() > 255 || p.len() > 255 {
        return Err("SOCKS5: Benutzername/Passwort zu lang (max. 255 Bytes)".into());
    }
    let mut v = Vec::with_capacity(3 + u.len() + p.len());
    v.push(1);
    v.push(u.len() as u8);
    v.extend_from_slice(u);
    v.push(p.len() as u8);
    v.extend_from_slice(p);
    Ok(v)
}

pub fn socks5_parse_auth_reply(reply: [u8; 2]) -> Result<(), String> {
    if reply[0] != 1 {
        return Err("SOCKS5: ungültige Anmeldeantwort".into());
    }
    if reply[1] != 0 {
        return Err("SOCKS5: Benutzername oder Passwort falsch".into());
    }
    Ok(())
}

/// CONNECT request. Names go as ATYP 3 (domain) so the proxy resolves
/// them; IP literals as ATYP 1 / 4.
pub fn socks5_connect_request(host: &str, port: u16) -> Result<Vec<u8>, String> {
    let mut v = vec![SOCKS_VER, 1, 0];
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    match bare.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            v.push(1);
            v.extend_from_slice(&ip.octets());
        }
        Ok(IpAddr::V6(ip)) => {
            v.push(4);
            v.extend_from_slice(&ip.octets());
        }
        Err(_) => {
            let h = bare.as_bytes();
            if h.is_empty() || h.len() > 255 {
                return Err("SOCKS5: Hostname ungültig".into());
            }
            v.push(3);
            v.push(h.len() as u8);
            v.extend_from_slice(h);
        }
    }
    v.extend_from_slice(&port.to_be_bytes());
    Ok(v)
}

/// Total length of a CONNECT reply, given its first 5 bytes.
pub fn socks5_reply_len(first5: &[u8; 5]) -> Result<usize, String> {
    if first5[0] != SOCKS_VER {
        return Err("SOCKS5: ungültige Antwort".into());
    }
    Ok(match first5[3] {
        1 => 4 + 4 + 2,
        4 => 4 + 16 + 2,
        3 => 4 + 1 + first5[4] as usize + 2,
        a => return Err(format!("SOCKS5: unbekannter Adresstyp {a}")),
    })
}

/// Check the reply code (REP) of a CONNECT reply.
pub fn socks5_check_reply(reply: &[u8]) -> Result<(), String> {
    if reply.len() < 2 || reply[0] != SOCKS_VER {
        return Err("SOCKS5: ungültige Antwort".into());
    }
    let msg = match reply[1] {
        0 => return Ok(()),
        1 => "allgemeiner Fehler",
        2 => "Verbindung nicht erlaubt",
        3 => "Netz nicht erreichbar",
        4 => "Host nicht erreichbar",
        5 => "Verbindung abgelehnt",
        6 => "TTL abgelaufen",
        7 => "Befehl nicht unterstützt",
        8 => "Adresstyp nicht unterstützt",
        _ => "unbekannter Fehler",
    };
    Err(format!("SOCKS5: {msg}"))
}

/* ------------------------------------------------------------ HTTP CONNECT */

/// `CONNECT host:port` request head (with Basic auth if given).
pub fn http_connect_request(host: &str, port: u16, auth: Option<(&str, &str)>) -> String {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let target = if bare.contains(':') { format!("[{bare}]:{port}") } else { format!("{bare}:{port}") };
    let mut s = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n");
    if let Some((u, p)) = auth {
        let token = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{p}"));
        s.push_str(&format!("Proxy-Authorization: Basic {token}\r\n"));
    }
    s.push_str("Proxy-Connection: keep-alive\r\n\r\n");
    s
}

/// Status code of a proxy's response head; Ok for 2xx.
pub fn http_connect_status(head: &[u8]) -> Result<u16, String> {
    let text = std::str::from_utf8(head).map_err(|_| "HTTP-Proxy: ungültige Antwort")?;
    let line = text.lines().next().unwrap_or("");
    let mut parts = line.split_whitespace();
    let ver = parts.next().unwrap_or("");
    if !ver.starts_with("HTTP/1.") {
        return Err("HTTP-Proxy: keine HTTP-Antwort".into());
    }
    let code: u16 = parts.next().and_then(|c| c.parse().ok()).ok_or("HTTP-Proxy: ungültiger Status")?;
    match code {
        200..=299 => Ok(code),
        407 => Err("HTTP-Proxy: Anmeldung erforderlich oder falsch (407)".into()),
        403 => Err("HTTP-Proxy: Ziel verboten (403)".into()),
        c => Err(format!("HTTP-Proxy: Fehler {c}")),
    }
}

/* ------------------------------------------------------------------- async */

async fn read_exact<S: AsyncRead + Unpin>(s: &mut S, buf: &mut [u8]) -> Result<(), String> {
    s.read_exact(buf).await.map(|_| ()).map_err(|e| format!("Proxy: Verbindung abgebrochen ({e})"))
}

async fn write_all<S: AsyncWrite + Unpin>(s: &mut S, buf: &[u8]) -> Result<(), String> {
    s.write_all(buf).await.map_err(|e| format!("Proxy: Schreiben fehlgeschlagen ({e})"))
}

/// SOCKS5 handshake on `s` (already connected to the proxy) to host:port.
pub async fn socks5_handshake<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    auth: Option<(&str, &str)>,
    host: &str,
    port: u16,
) -> Result<(), String> {
    let with_auth = auth.is_some();
    write_all(s, &socks5_greeting(with_auth)).await?;
    let mut r = [0u8; 2];
    read_exact(s, &mut r).await?;
    socks5_parse_method(r, with_auth)?;
    if let Some((u, p)) = auth {
        write_all(s, &socks5_auth_request(u, p)?).await?;
        read_exact(s, &mut r).await?;
        socks5_parse_auth_reply(r)?;
    }
    write_all(s, &socks5_connect_request(host, port)?).await?;
    let mut first = [0u8; 5];
    read_exact(s, &mut first).await?;
    socks5_check_reply(&first)?;
    let total = socks5_reply_len(&first)?;
    let mut rest = vec![0u8; total - 5];
    read_exact(s, &mut rest).await?;
    Ok(())
}

/// HTTP CONNECT handshake. Reads the response head byte by byte so no
/// tunnel bytes are swallowed.
pub async fn http_connect_handshake<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    auth: Option<(&str, &str)>,
    host: &str,
    port: u16,
) -> Result<(), String> {
    write_all(s, http_connect_request(host, port, auth).as_bytes()).await?;
    let mut head = Vec::with_capacity(256);
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        read_exact(s, &mut b).await?;
        head.push(b[0]);
        if head.len() > HTTP_HEAD_MAX {
            return Err("HTTP-Proxy: Antwort zu groß".into());
        }
    }
    http_connect_status(&head).map(|_| ())
}

/// Open a tunnel to host:port through `up` on an already connected stream.
pub async fn handshake<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    up: &Upstream,
    host: &str,
    port: u16,
) -> Result<(), String> {
    let auth = up.auth.as_ref().map(|(u, p)| (u.as_str(), p.as_str()));
    let fut = async {
        match up.kind {
            ProxyKind::Socks5 => socks5_handshake(s, auth, host, port).await,
            ProxyKind::Http => http_connect_handshake(s, auth, host, port).await,
        }
    };
    tokio::time::timeout(HANDSHAKE_TIMEOUT, fut).await.map_err(|_| "Proxy: Zeitüberschreitung".to_string())?
}

/// Connect to the upstream and open a tunnel to host:port.
pub async fn connect(up: &Upstream, host: &str, port: u16) -> Result<tokio::net::TcpStream, String> {
    let mut s = tokio::time::timeout(Duration::from_secs(10), tokio::net::TcpStream::connect(up.addr()))
        .await
        .map_err(|_| format!("Proxy {} nicht erreichbar (Zeitüberschreitung)", up.addr()))?
        .map_err(|e| format!("Proxy {} nicht erreichbar: {e}", up.addr()))?;
    let _ = s.set_nodelay(true);
    handshake(&mut s, up, host, port).await?;
    Ok(s)
}

/* ----------------------------------------------- local proxy (client side) */

const HEAD_MAX: usize = 32 * 1024;

async fn read_head(sock: &mut tokio::net::TcpStream) -> Result<(Vec<u8>, Vec<u8>), String> {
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

async fn fail(sock: &mut tokio::net::TcpStream, code: &str) {
    let _ = sock
        .write_all(format!("HTTP/1.1 {code}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes())
        .await;
}

/// Serve one client of PopBro's local proxy (Chromium speaking HTTP proxy):
/// parse `CONNECT` / absolute-URI request, open the remote side with `dial`
/// (DoH + direct, or through an upstream), then relay bytes until either
/// side closes or `cancel` fires ("Neue Identität", mode switch).
pub async fn serve_client<D, F, C>(mut sock: tokio::net::TcpStream, dial: D, cancel: C) -> Result<(), String>
where
    D: FnOnce(String, u16) -> F,
    F: std::future::Future<Output = Result<tokio::net::TcpStream, String>>,
    C: std::future::Future<Output = ()>,
{
    use crate::private_rules::{parse_proxy_request, ProxyRequest};
    let _ = sock.set_nodelay(true);
    let (head, rest) = read_head(&mut sock).await?;
    let req = match parse_proxy_request(&head) {
        Ok(r) => r,
        Err(e) => {
            fail(&mut sock, "400 Bad Request").await;
            return Err(e);
        }
    };
    let (host, port) = match &req {
        ProxyRequest::Connect { host, port } | ProxyRequest::Forward { host, port, .. } => (host.clone(), *port),
    };
    let mut remote = match dial(host, port).await {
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
    let relay = tokio::io::copy_bidirectional(&mut sock, &mut remote);
    futures_util::pin_mut!(relay, cancel);
    match futures_util::future::select(relay, cancel).await {
        futures_util::future::Either::Left((r, _)) => r.map(|_| ()).map_err(|e| e.to_string()),
        futures_util::future::Either::Right(_) => Err("cancelled".into()),
    }
}

/* --------------------------------------------------------- connection test */

/// Fields of Cloudflare's `/cdn-cgi/trace` answer we show: (ip, loc).
pub fn parse_trace(body: &str) -> Option<(String, String)> {
    let mut ip = None;
    let mut loc = String::new();
    for l in body.lines() {
        if let Some(v) = l.strip_prefix("ip=") {
            ip = v.trim().parse::<IpAddr>().ok().map(|i| i.to_string());
        } else if let Some(v) = l.strip_prefix("loc=") {
            loc = v.trim().chars().filter(char::is_ascii_alphabetic).take(2).collect();
        }
    }
    Some((ip?, loc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socks5_encoding() {
        assert_eq!(socks5_greeting(false), [5, 1, 0]);
        assert_eq!(socks5_greeting(true), [5, 1, 2]);
        assert_eq!(socks5_parse_method([5, 0], false), Ok(0));
        assert!(socks5_parse_method([5, 0xff], false).unwrap_err().contains("Anmeldung"));
        assert!(socks5_parse_method([4, 0], false).is_err());
        assert!(socks5_parse_method([5, 0], true).is_err());
        assert_eq!(socks5_auth_request("ab", "c").unwrap(), vec![1, 2, b'a', b'b', 1, b'c']);
        assert!(socks5_auth_request("", "x").is_err());
        assert!(socks5_auth_request(&"u".repeat(256), "x").is_err());
        assert!(socks5_parse_auth_reply([1, 0]).is_ok());
        assert!(socks5_parse_auth_reply([1, 1]).unwrap_err().contains("falsch"));
        assert_eq!(
            socks5_connect_request("example.com", 443).unwrap(),
            [&[5u8, 1, 0, 3, 11][..], b"example.com", &[1, 187]].concat()
        );
        assert_eq!(socks5_connect_request("1.2.3.4", 80).unwrap(), vec![5, 1, 0, 1, 1, 2, 3, 4, 0, 80]);
        let v6 = socks5_connect_request("[::1]", 80).unwrap();
        assert_eq!((v6[3], v6.len()), (4, 4 + 16 + 2));
        assert_eq!(socks5_reply_len(&[5, 0, 0, 1, 0]), Ok(10));
        assert_eq!(socks5_reply_len(&[5, 0, 0, 3, 7]), Ok(14));
        assert_eq!(socks5_reply_len(&[5, 0, 0, 4, 0]), Ok(22));
        assert!(socks5_check_reply(&[5, 0]).is_ok());
        assert!(socks5_check_reply(&[5, 4]).unwrap_err().contains("Host"));
    }

    #[test]
    fn http_connect() {
        assert_eq!(
            http_connect_request("example.com", 443, None),
            "CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\nProxy-Connection: keep-alive\r\n\r\n"
        );
        let r = http_connect_request("::1", 443, Some(("Aladdin", "open sesame")));
        assert!(r.starts_with("CONNECT [::1]:443 HTTP/1.1\r\n"));
        assert!(r.contains("Proxy-Authorization: Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ==\r\n"));
        assert_eq!(http_connect_status(b"HTTP/1.1 200 Connection established\r\n\r\n"), Ok(200));
        assert_eq!(http_connect_status(b"HTTP/1.0 200 OK\r\nX: y\r\n\r\n"), Ok(200));
        assert!(http_connect_status(b"HTTP/1.1 407 Proxy Authentication Required\r\n\r\n").unwrap_err().contains("407"));
        assert!(http_connect_status(b"SSH-2.0-OpenSSH\r\n\r\n").is_err());
    }

    #[test]
    fn hosts_and_trace() {
        assert!(valid_host("proxy.example.com"));
        assert!(valid_host("10.0.0.1"));
        assert!(valid_host("[2001:db8::1]"));
        assert!(!valid_host("http://x"));
        assert!(!valid_host("a b"));
        assert!(!valid_host(""));
        let t = "fl=1\nh=www.cloudflare.com\nip=185.220.101.4\nts=1\nloc=DE\ntls=TLSv1.3\n";
        assert_eq!(parse_trace(t), Some(("185.220.101.4".into(), "DE".into())));
        assert_eq!(parse_trace("ip=<script>\n"), None);
        let up = Upstream { kind: ProxyKind::Socks5, host: "::1".into(), port: 9050, auth: None };
        assert_eq!(up.addr(), "[::1]:9050");
    }
}
