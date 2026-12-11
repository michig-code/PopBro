//! Pure helpers of the private mode (no Tauri / Windows types, unit-tested):
//! HTTPS upgrade, site matching for the cookie import, cookie attribute
//! mapping, the RFC 8484 DNS wire format used by the DoH resolver and the
//! request-head parser of the local private proxy.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::scriptguard_rules::{host_of, registrable_domain};

/* ------------------------------------------------------------ HTTPS-only */

/// `http://host[:80]/x` -> `https://host/x`. Other schemes: None.
/// A non-default port is kept (the upgrade may then fail; the UI offers the
/// unencrypted page as an explicit exception).
pub fn upgrade_to_https(url: &str) -> Option<String> {
    let rest = strip_prefix_ci(url, "http://")?;
    let split = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (auth, tail) = rest.split_at(split);
    let auth = auth.strip_suffix(":80").unwrap_or(auth);
    if auth.is_empty() {
        return None;
    }
    let tail = if tail.is_empty() { "/" } else { tail };
    Some(format!("https://{auth}{tail}"))
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    (s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix)).then(|| &s[prefix.len()..])
}

pub fn is_http(url: &str) -> bool {
    strip_prefix_ci(url, "http://").is_some()
}

/// The "site" a cookie decision is remembered for (registrable domain).
pub fn site_of(url: &str) -> Option<String> {
    host_of(url).map(|h| registrable_domain(&h))
}

/// Cross-site = different registrable domains (or unknown hosts).
pub fn is_cross_site(a: &str, b: &str) -> bool {
    match (site_of(a), site_of(b)) {
        (Some(x), Some(y)) => x != y,
        _ => true,
    }
}

/// `https://a.example.com/path?q` -> `https://a.example.com/` (what a strict
/// cross-site Referer may reveal).
pub fn referer_origin(referer: &str) -> Option<String> {
    let (scheme, rest) = referer.split_once("://")?;
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
        return None;
    }
    let auth = rest.split(['/', '?', '#']).next()?;
    let auth = auth.rsplit('@').next()?; // never forward credentials
    (!auth.is_empty()).then(|| format!("{}://{auth}/", scheme.to_ascii_lowercase()))
}

/// URLs whose cookies are read from the normal profile for `target`:
/// the page itself, its host root and the registrable domain (+ www).
pub fn cookie_source_urls(target: &str) -> Vec<String> {
    let mut out = vec![target.to_string()];
    if let Some(host) = host_of(target) {
        let site = registrable_domain(&host);
        for u in [
            format!("https://{host}/"),
            format!("https://{site}/"),
            format!("https://www.{site}/"),
        ] {
            if !out.contains(&u) {
                out.push(u);
            }
        }
    }
    out
}

/// Does a cookie's Domain attribute belong to `site` (registrable domain)?
pub fn cookie_domain_matches(cookie_domain: &str, site: &str) -> bool {
    let d = cookie_domain.trim_start_matches('.').trim_end_matches('.').to_ascii_lowercase();
    let site = site.to_ascii_lowercase();
    !d.is_empty() && (d == site || d.ends_with(&format!(".{site}")))
}

/* --------------------------------------------------------------- cookies */

/// WebView2 COREWEBVIEW2_COOKIE_SAME_SITE_KIND values.
pub const SAME_SITE_NONE: i32 = 0;
pub const SAME_SITE_LAX: i32 = 1;
pub const SAME_SITE_STRICT: i32 = 2;

/// Plain copy of an ICoreWebView2Cookie (Send-able between threads).
#[derive(Clone, Debug, PartialEq)]
pub struct CookieData {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    /// Seconds since the UNIX epoch; ignored for session cookies.
    pub expires: f64,
    pub http_only: bool,
    pub secure: bool,
    pub same_site: i32,
    pub session: bool,
}

/// Make a cookie from the normal profile acceptable for the private
/// profile, or drop it: expired, nameless, foreign-site or prefix-violating
/// cookies are skipped; SameSite=None without Secure is downgraded to Lax
/// (Chromium would reject it otherwise).
pub fn sanitize_cookie(c: &CookieData, site: &str, now_secs: f64) -> Option<CookieData> {
    if c.name.is_empty() || !cookie_domain_matches(&c.domain, site) {
        return None;
    }
    if !c.session && c.expires > 0.0 && c.expires <= now_secs {
        return None;
    }
    if c.name.starts_with("__Secure-") && !c.secure {
        return None;
    }
    if c.name.starts_with("__Host-") && (!c.secure || c.path != "/" || c.domain.starts_with('.')) {
        return None;
    }
    let mut out = c.clone();
    if out.path.is_empty() {
        out.path = "/".into();
    }
    if !(SAME_SITE_NONE..=SAME_SITE_STRICT).contains(&out.same_site) {
        out.same_site = SAME_SITE_LAX;
    }
    if out.same_site == SAME_SITE_NONE && !out.secure {
        out.same_site = SAME_SITE_LAX;
    }
    Some(out)
}

/// Dedupe by (name, domain, path), keeping the first occurrence.
pub fn dedupe_cookies(list: Vec<CookieData>) -> Vec<CookieData> {
    let mut out: Vec<CookieData> = Vec::new();
    for c in list {
        if !out.iter().any(|o| o.name == c.name && o.domain.eq_ignore_ascii_case(&c.domain) && o.path == c.path) {
            out.push(c);
        }
    }
    out
}

/* ---------------------------------------------------- DNS-over-HTTPS (8484) */

pub const QTYPE_A: u16 = 1;
pub const QTYPE_AAAA: u16 = 28;

/// DNS query message (RD set, one question, class IN).
pub fn dns_query(name: &str, qtype: u16, id: u16) -> Result<Vec<u8>, String> {
    let name = name.trim_end_matches('.');
    if name.is_empty() || name.len() > 253 {
        return Err("bad name".into());
    }
    let mut m = Vec::with_capacity(18 + name.len());
    m.extend_from_slice(&id.to_be_bytes());
    m.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]); // RD, QD=1
    for label in name.split('.') {
        if label.is_empty() || label.len() > 63 || !label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return Err("bad label".into());
        }
        m.push(label.len() as u8);
        m.extend(label.bytes().map(|b| b.to_ascii_lowercase()));
    }
    m.push(0);
    m.extend_from_slice(&qtype.to_be_bytes());
    m.extend_from_slice(&1u16.to_be_bytes());
    Ok(m)
}

fn skip_name(m: &[u8], mut i: usize) -> Result<usize, String> {
    for _ in 0..128 {
        let len = *m.get(i).ok_or("truncated name")? as usize;
        if len == 0 {
            return Ok(i + 1);
        }
        if len & 0xC0 == 0xC0 {
            return Ok(i + 2); // compression pointer ends the name here
        }
        i += 1 + len;
    }
    Err("name too long".into())
}

fn u16_at(m: &[u8], i: usize) -> Result<u16, String> {
    Ok(u16::from_be_bytes([*m.get(i).ok_or("truncated")?, *m.get(i + 1).ok_or("truncated")?]))
}

fn u32_at(m: &[u8], i: usize) -> Result<u32, String> {
    Ok(((u16_at(m, i)? as u32) << 16) | u16_at(m, i + 2)? as u32)
}

/// Addresses (+ smallest TTL) of a DNS response to `dns_query(.., qtype, id)`.
/// CNAME chains are followed implicitly: resolvers put the final A/AAAA
/// records into the answer section. NXDOMAIN / no records: empty list.
pub fn dns_parse(m: &[u8], id: u16, qtype: u16) -> Result<(Vec<IpAddr>, u32), String> {
    if m.len() < 12 || u16_at(m, 0)? != id {
        return Err("bad header".into());
    }
    let flags = u16_at(m, 2)?;
    if flags & 0x8000 == 0 {
        return Err("not a response".into());
    }
    let rcode = flags & 0x000F;
    if rcode == 3 {
        return Ok((Vec::new(), 60)); // NXDOMAIN
    }
    if rcode != 0 {
        return Err(format!("rcode {rcode}"));
    }
    let qd = u16_at(m, 4)?;
    let an = u16_at(m, 6)?;
    let mut i = 12;
    for _ in 0..qd {
        i = skip_name(m, i)? + 4;
    }
    let mut ips = Vec::new();
    let mut ttl = u32::MAX;
    for _ in 0..an {
        i = skip_name(m, i)?;
        let typ = u16_at(m, i)?;
        let class = u16_at(m, i + 2)?;
        let rttl = u32_at(m, i + 4)?;
        let len = u16_at(m, i + 8)? as usize;
        let data = m.get(i + 10..i + 10 + len).ok_or("truncated rdata")?;
        i += 10 + len;
        if class != 1 || typ != qtype {
            continue;
        }
        match (typ, len) {
            (QTYPE_A, 4) => ips.push(IpAddr::V4(Ipv4Addr::new(data[0], data[1], data[2], data[3]))),
            (QTYPE_AAAA, 16) => {
                let mut b = [0u8; 16];
                b.copy_from_slice(data);
                ips.push(IpAddr::V6(Ipv6Addr::from(b)));
            }
            _ => continue,
        }
        ttl = ttl.min(rttl);
    }
    if ips.is_empty() {
        ttl = 60;
    }
    Ok((ips, ttl.clamp(30, 600)))
}

/// RFC 4648 base64url without padding (the `?dns=` GET parameter).
pub fn base64url(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        let chars = c.len() + 1;
        for k in 0..chars {
            out.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
        }
    }
    out
}

/// Encrypted-DNS providers for private windows. The resolver connects to the
/// fixed IP (no plaintext bootstrap lookup) and verifies the TLS certificate
/// for `host`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DohProvider {
    Cloudflare,
    Quad9,
    Mullvad,
}

impl DohProvider {
    pub fn from_code(s: &str) -> Option<Self> {
        match s {
            "cloudflare" => Some(Self::Cloudflare),
            "quad9" => Some(Self::Quad9),
            "mullvad" => Some(Self::Mullvad),
            _ => None,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Self::Cloudflare => "cloudflare",
            Self::Quad9 => "quad9",
            Self::Mullvad => "mullvad",
        }
    }
    pub fn host(self) -> &'static str {
        match self {
            Self::Cloudflare => "cloudflare-dns.com",
            Self::Quad9 => "dns.quad9.net",
            Self::Mullvad => "dns.mullvad.net",
        }
    }
    pub fn ips(self) -> &'static [IpAddr] {
        const CF: &[IpAddr] = &[IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), IpAddr::V4(Ipv4Addr::new(1, 0, 0, 1))];
        const Q9: &[IpAddr] = &[IpAddr::V4(Ipv4Addr::new(9, 9, 9, 9)), IpAddr::V4(Ipv4Addr::new(149, 112, 112, 112))];
        const MV: &[IpAddr] = &[IpAddr::V4(Ipv4Addr::new(194, 242, 2, 2))];
        match self {
            Self::Cloudflare => CF,
            Self::Quad9 => Q9,
            Self::Mullvad => MV,
        }
    }
    pub fn query_url(self, msg: &[u8]) -> String {
        format!("https://{}/dns-query?dns={}", self.host(), base64url(msg))
    }
}

/* ------------------------------------------------------- local proxy */

#[derive(Debug, PartialEq)]
pub enum ProxyRequest {
    /// `CONNECT host:port` (HTTPS / WSS tunnels).
    Connect { host: String, port: u16 },
    /// Plain HTTP via absolute URI; `head` is the rewritten request head
    /// (origin-form target, proxy headers removed, `Connection: close`).
    Forward { host: String, port: u16, head: Vec<u8> },
}

/// Parse a proxy request head (everything up to and including CRLFCRLF).
pub fn parse_proxy_request(head: &[u8]) -> Result<ProxyRequest, String> {
    let text = std::str::from_utf8(head).map_err(|_| "non-utf8 head")?;
    let mut lines = text.split("\r\n");
    let first = lines.next().ok_or("empty")?;
    let mut parts = first.split(' ');
    let (method, target, version) = (
        parts.next().ok_or("no method")?,
        parts.next().ok_or("no target")?,
        parts.next().ok_or("no version")?,
    );
    if !version.starts_with("HTTP/1.") || parts.next().is_some() {
        return Err("bad request line".into());
    }
    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = split_host_port(target, None)?;
        return Ok(ProxyRequest::Connect { host, port });
    }
    let rest = strip_prefix_ci(target, "http://").ok_or("only http:// targets")?;
    let split = rest.find(['/', '?']).unwrap_or(rest.len());
    let (auth, path) = rest.split_at(split);
    let path = match path {
        "" => "/".to_string(),
        p if p.starts_with('?') => format!("/{p}"),
        p => p.to_string(),
    };
    let path = path.split('#').next().unwrap_or("/");
    if auth.contains('@') {
        return Err("credentials in proxy target".into());
    }
    let (host, port) = split_host_port(auth, Some(80))?;
    let mut out = format!("{method} {path} {version}\r\n");
    for l in lines {
        if l.is_empty() {
            continue;
        }
        let name = l.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
        if matches!(name.as_str(), "proxy-connection" | "proxy-authorization" | "connection" | "keep-alive") {
            continue;
        }
        out.push_str(l);
        out.push_str("\r\n");
    }
    out.push_str("Connection: close\r\n\r\n");
    Ok(ProxyRequest::Forward { host, port, head: out.into_bytes() })
}

fn split_host_port(auth: &str, default: Option<u16>) -> Result<(String, u16), String> {
    let (host, port) = if let Some(v6) = auth.strip_prefix('[') {
        let (h, rest) = v6.split_once(']').ok_or("bad ipv6")?;
        (h, rest.strip_prefix(':'))
    } else {
        match auth.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (auth, None),
        }
    };
    let port = match port {
        Some(p) => p.parse::<u16>().map_err(|_| "bad port")?,
        None => default.ok_or("missing port")?,
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || port == 0 {
        return Err("bad host".into());
    }
    Ok((host, port))
}

/// Destinations the private proxy refuses: loopback / unspecified (would loop
/// back into PopBro or local services) and multicast.
pub fn forbidden_destination(ip: &IpAddr) -> bool {
    ip.is_loopback() || ip.is_unspecified() || ip.is_multicast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade() {
        assert_eq!(upgrade_to_https("http://example.com").as_deref(), Some("https://example.com/"));
        assert_eq!(upgrade_to_https("HTTP://Example.com:80/a?b#c").as_deref(), Some("https://Example.com/a?b#c"));
        assert_eq!(upgrade_to_https("http://x.de:8080/p").as_deref(), Some("https://x.de:8080/p"));
        assert_eq!(upgrade_to_https("http://x.de?q=1").as_deref(), Some("https://x.de?q=1"));
        assert_eq!(upgrade_to_https("https://x.de/"), None);
        assert_eq!(upgrade_to_https("http:///nohost"), None);
        assert_eq!(upgrade_to_https("about:blank"), None);
    }

    #[test]
    fn sites() {
        assert_eq!(site_of("https://mail.google.com/x").as_deref(), Some("google.com"));
        assert_eq!(site_of("https://a.b.bbc.co.uk/").as_deref(), Some("bbc.co.uk"));
        assert!(!is_cross_site("https://a.example.com/", "https://www.example.com/x"));
        assert!(is_cross_site("https://example.com/", "https://example.org/"));
        assert_eq!(referer_origin("https://u:p@a.example.com/path?q=1").as_deref(), Some("https://a.example.com/"));
        assert_eq!(referer_origin("ftp://x/"), None);
    }

    #[test]
    fn cookie_urls_and_domains() {
        let u = cookie_source_urls("https://mail.google.com/inbox");
        assert_eq!(u, vec![
            "https://mail.google.com/inbox",
            "https://mail.google.com/",
            "https://google.com/",
            "https://www.google.com/",
        ]);
        assert!(cookie_domain_matches(".google.com", "google.com"));
        assert!(cookie_domain_matches("mail.google.com", "google.com"));
        assert!(!cookie_domain_matches("evilgoogle.com", "google.com"));
        assert!(!cookie_domain_matches("google.com.evil.net", "google.com"));
        assert!(!cookie_domain_matches("", "google.com"));
    }

    fn ck(name: &str, domain: &str) -> CookieData {
        CookieData {
            name: name.into(), value: "v".into(), domain: domain.into(), path: "/".into(),
            expires: 2_000_000_000.0, http_only: true, secure: true, same_site: SAME_SITE_LAX, session: false,
        }
    }

    #[test]
    fn cookie_mapping() {
        let now = 1_800_000_000.0;
        let c = ck("sid", ".example.com");
        assert_eq!(sanitize_cookie(&c, "example.com", now), Some(c.clone()));
        // foreign / expired / nameless
        assert_eq!(sanitize_cookie(&ck("a", "other.com"), "example.com", now), None);
        let mut e = ck("a", "example.com");
        e.expires = now - 1.0;
        assert_eq!(sanitize_cookie(&e, "example.com", now), None);
        e.session = true; // session cookies have no meaningful expiry
        assert!(sanitize_cookie(&e, "example.com", now).is_some());
        assert_eq!(sanitize_cookie(&ck("", "example.com"), "example.com", now), None);
        // SameSite=None needs Secure
        let mut n = ck("n", "example.com");
        n.same_site = SAME_SITE_NONE;
        n.secure = false;
        assert_eq!(sanitize_cookie(&n, "example.com", now).unwrap().same_site, SAME_SITE_LAX);
        n.secure = true;
        assert_eq!(sanitize_cookie(&n, "example.com", now).unwrap().same_site, SAME_SITE_NONE);
        // cookie prefixes
        let mut h = ck("__Host-x", "example.com");
        assert!(sanitize_cookie(&h, "example.com", now).is_some());
        h.domain = ".example.com".into();
        assert_eq!(sanitize_cookie(&h, "example.com", now), None);
        let mut s = ck("__Secure-x", "example.com");
        s.secure = false;
        assert_eq!(sanitize_cookie(&s, "example.com", now), None);
        // empty path -> "/", odd SameSite -> Lax
        let mut p = ck("p", "example.com");
        p.path.clear();
        p.same_site = 9;
        let p = sanitize_cookie(&p, "example.com", now).unwrap();
        assert_eq!((p.path.as_str(), p.same_site), ("/", SAME_SITE_LAX));
        // dedupe
        let d = dedupe_cookies(vec![ck("a", "x.com"), ck("a", "X.com"), ck("b", "x.com")]);
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn dns_roundtrip() {
        let q = dns_query("Example.COM.", QTYPE_A, 0xBEEF).unwrap();
        assert_eq!(&q[..4], &[0xBE, 0xEF, 0x01, 0x00]);
        assert_eq!(&q[12..25], b"\x07example\x03com\x00");
        assert!(dns_query("bad..name", QTYPE_A, 1).is_err());
        assert!(dns_query("sp ace.com", QTYPE_A, 1).is_err());

        // response: question + CNAME + 2 A records (compressed names)
        let mut r = q.clone();
        r[2] = 0x81;
        r[3] = 0x80;
        r[7] = 3; // ANCOUNT
        // CNAME example.com -> a.example.com (rdata uses a pointer)
        r.extend_from_slice(&[0xC0, 12, 0, 5, 0, 1, 0, 0, 1, 0, 0, 4, 1, b'a', 0xC0, 12]);
        let a_name = 12 + 13 + 4 + 12; // offset of "a" label in the CNAME rdata
        r.extend_from_slice(&[0xC0, a_name as u8, 0, 1, 0, 1, 0, 0, 0, 120, 0, 4, 93, 184, 216, 34]);
        r.extend_from_slice(&[0xC0, a_name as u8, 0, 1, 0, 1, 0, 0, 0, 20, 0, 4, 93, 184, 216, 35]);
        let (ips, ttl) = dns_parse(&r, 0xBEEF, QTYPE_A).unwrap();
        assert_eq!(ips, vec!["93.184.216.34".parse::<IpAddr>().unwrap(), "93.184.216.35".parse().unwrap()]);
        assert_eq!(ttl, 30); // 20 clamped up
        assert!(dns_parse(&r, 0x1234, QTYPE_A).is_err());
        // NXDOMAIN
        let mut nx = q.clone();
        nx[2] = 0x81;
        nx[3] = 0x83;
        assert!(dns_parse(&nx, 0xBEEF, QTYPE_A).unwrap().0.is_empty());
        // truncated
        assert!(dns_parse(&r[..r.len() - 3], 0xBEEF, QTYPE_A).is_err());
        // AAAA
        let q6 = dns_query("x.de", QTYPE_AAAA, 7).unwrap();
        let mut r6 = q6.clone();
        r6[2] = 0x81;
        r6[7] = 1;
        r6.extend_from_slice(&[0xC0, 12, 0, 28, 0, 1, 0, 0, 1, 0, 0, 16]);
        r6.extend_from_slice(&"2001:db8::1".parse::<Ipv6Addr>().unwrap().octets());
        assert_eq!(dns_parse(&r6, 7, QTYPE_AAAA).unwrap().0, vec!["2001:db8::1".parse::<IpAddr>().unwrap()]);
    }

    #[test]
    fn b64url() {
        assert_eq!(base64url(b""), "");
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(&[0xFB, 0xFF]), "-_8");
        // RFC 8484 example query for www.example.com A
        let q = dns_query("www.example.com", QTYPE_A, 0).unwrap();
        assert_eq!(base64url(&q), "AAABAAABAAAAAAAAA3d3dwdleGFtcGxlA2NvbQAAAQAB");
        assert!(DohProvider::Quad9.query_url(&q).starts_with("https://dns.quad9.net/dns-query?dns=AAAB"));
        assert_eq!(DohProvider::from_code("mullvad"), Some(DohProvider::Mullvad));
        assert_eq!(DohProvider::from_code("x"), None);
    }

    #[test]
    fn proxy_requests() {
        assert_eq!(
            parse_proxy_request(b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n").unwrap(),
            ProxyRequest::Connect { host: "example.com".into(), port: 443 }
        );
        assert_eq!(
            parse_proxy_request(b"CONNECT [2001:db8::1]:8443 HTTP/1.1\r\n\r\n").unwrap(),
            ProxyRequest::Connect { host: "2001:db8::1".into(), port: 8443 }
        );
        assert!(parse_proxy_request(b"CONNECT example.com HTTP/1.1\r\n\r\n").is_err());
        let r = parse_proxy_request(
            b"GET http://Example.com:8080/a?b=1 HTTP/1.1\r\nHost: example.com:8080\r\nProxy-Connection: keep-alive\r\nConnection: keep-alive\r\nAccept: */*\r\n\r\n",
        )
        .unwrap();
        match r {
            ProxyRequest::Forward { host, port, head } => {
                assert_eq!((host.as_str(), port), ("example.com", 8080));
                assert_eq!(
                    String::from_utf8(head).unwrap(),
                    "GET /a?b=1 HTTP/1.1\r\nHost: example.com:8080\r\nAccept: */*\r\nConnection: close\r\n\r\n"
                );
            }
            _ => panic!(),
        }
        match parse_proxy_request(b"GET http://x.de HTTP/1.1\r\n\r\n").unwrap() {
            ProxyRequest::Forward { port, head, .. } => {
                assert_eq!(port, 80);
                assert!(head.starts_with(b"GET / HTTP/1.1\r\n"));
            }
            _ => panic!(),
        }
        assert!(parse_proxy_request(b"GET /relative HTTP/1.1\r\n\r\n").is_err());
        assert!(parse_proxy_request(b"GET http://u:p@x.de/ HTTP/1.1\r\n\r\n").is_err());
        assert!(forbidden_destination(&"127.0.0.1".parse().unwrap()));
        assert!(forbidden_destination(&"::1".parse().unwrap()));
        assert!(!forbidden_destination(&"192.168.1.1".parse().unwrap()));
    }
}
