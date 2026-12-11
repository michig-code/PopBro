//! Pure matching logic of the tracker blocker (no tauri / windows deps, so it
//! can be unit-tested anywhere).

use std::collections::HashSet;

/// Embedded curated list: one domain per line, `#` starts a comment.
pub const BLOCKLIST: &str = include_str!("../blocklist.txt");

/// Second-level labels that form a public suffix together with a ccTLD
/// (`example.co.uk` -> registrable domain `example.co.uk`). Small heuristic
/// set instead of the full public suffix list.
const SLD_SUFFIXES: &[&str] = &["co", "com", "net", "org", "gov", "edu", "ac", "ne", "or", "go"];

pub struct Rules {
    domains: HashSet<String>,
}

impl Rules {
    pub fn parse(list: &str) -> Self {
        let domains = list
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim().to_ascii_lowercase())
            .filter(|l| !l.is_empty())
            .collect();
        Rules { domains }
    }

    pub fn builtin() -> Self {
        Self::parse(BLOCKLIST)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.domains.len()
    }

    /// `host == domain` or `host` ends with `.domain` (for any listed domain).
    pub fn matches_host(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let mut rest = host.as_str();
        loop {
            if self.domains.contains(rest) {
                return true;
            }
            match rest.split_once('.') {
                Some((_, tail)) if tail.contains('.') || self.domains.contains(tail) => rest = tail,
                _ => return false,
            }
        }
    }

    /// Should a request to `request_url` made by a page at `page_url` be blocked?
    /// Only third-party requests to listed hosts are blocked.
    pub fn should_block(&self, page_url: &str, request_url: &str) -> Option<String> {
        let req = host_of(request_url)?;
        if !self.matches_host(&req) {
            return None;
        }
        match host_of(page_url) {
            Some(page) if registrable_domain(&page) == registrable_domain(&req) => None,
            _ => Some(req),
        }
    }
}

/// Extract the lowercase host of an http(s) URL (no port, no userinfo).
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let auth = rest.split(['/', '?', '#']).next()?;
    let auth = auth.rsplit('@').next()?;
    let host = if let Some(stripped) = auth.strip_prefix('[') {
        stripped.split(']').next()?
    } else {
        auth.split(':').next()?
    };
    let host = host.trim_end_matches('.');
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

/// "Last two labels" heuristic, three for `co.uk`-style suffixes. IPs and
/// single-label hosts are returned unchanged.
pub fn registrable_domain(host: &str) -> String {
    if host.parse::<std::net::IpAddr>().is_ok() || host.contains(':') {
        return host.to_string();
    }
    let labels: Vec<&str> = host.split('.').collect();
    let n = labels.len();
    if n <= 2 {
        return host.to_string();
    }
    let take = if labels[n - 1].len() == 2 && SLD_SUFFIXES.contains(&labels[n - 2]) { 3 } else { 2 };
    labels[n - take.min(n)..].join(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Rules {
        Rules::parse("doubleclick.net\nconnect.facebook.net\n# c\nbbc-ads.co.uk # x\n")
    }

    #[test]
    fn suffix_matching() {
        let r = rules();
        assert!(r.matches_host("doubleclick.net"));
        assert!(r.matches_host("ad.DoubleClick.net"));
        assert!(r.matches_host("a.b.doubleclick.net."));
        assert!(!r.matches_host("notdoubleclick.net"));
        assert!(!r.matches_host("doubleclick.net.evil.com"));
        assert!(r.matches_host("connect.facebook.net"));
        assert!(r.matches_host("x.connect.facebook.net"));
        assert!(!r.matches_host("facebook.net"));
        assert!(!r.matches_host("facebook.com"));
        assert!(r.matches_host("x.bbc-ads.co.uk"));
    }

    #[test]
    fn registrable() {
        assert_eq!(registrable_domain("www.example.com"), "example.com");
        assert_eq!(registrable_domain("a.b.example.co.uk"), "example.co.uk");
        assert_eq!(registrable_domain("example.co.uk"), "example.co.uk");
        assert_eq!(registrable_domain("localhost"), "localhost");
        assert_eq!(registrable_domain("127.0.0.1"), "127.0.0.1");
        assert_eq!(registrable_domain("a.example.de"), "example.de");
    }

    #[test]
    fn third_party_only() {
        let r = rules();
        let page = "https://www.news.com/a";
        assert_eq!(r.should_block(page, "https://securepubads.g.doubleclick.net/x?y=1").as_deref(), Some("securepubads.g.doubleclick.net"));
        assert_eq!(r.should_block(page, "https://news.com/app.js"), None);
        assert_eq!(r.should_block(page, "https://cdn.other.com/app.js"), None);
        // first party: the tracker's own site
        assert_eq!(r.should_block("https://ads.doubleclick.net/", "https://static.doubleclick.net/a.js"), None);
        // unknown page -> treated as third party
        assert!(r.should_block("about:blank", "https://doubleclick.net/p").is_some());
        // non-http requests are never blocked
        assert_eq!(r.should_block(page, "data:text/plain,hi"), None);
        assert_eq!(r.should_block(page, "wss://doubleclick.net/"), None);
    }

    #[test]
    fn host_parsing() {
        assert_eq!(host_of("https://user:pw@Example.com:8080/p?q#f").as_deref(), Some("example.com"));
        assert_eq!(host_of("http://[::1]:80/").as_deref(), Some("::1"));
        assert_eq!(host_of("ftp://x.com"), None);
        assert_eq!(host_of("https://a.com?x=1").as_deref(), Some("a.com"));
    }

    #[test]
    fn builtin_list_sane() {
        let r = Rules::builtin();
        assert!(r.len() >= 150, "{}", r.len());
        for ok in ["facebook.com", "youtube.com", "google.com", "gstatic.com", "fonts.googleapis.com", "googleapis.com", "cloudflare.com", "github.com"] {
            assert!(!r.matches_host(ok), "{ok} must not be blocked");
        }
        for bad in ["doubleclick.net", "www.google-analytics.com", "connect.facebook.net", "googletagmanager.com"] {
            assert!(r.matches_host(bad), "{bad}");
        }
    }
}
