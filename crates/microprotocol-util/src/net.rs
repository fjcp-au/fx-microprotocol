//! Proxy selection from the environment, the way Python's `requests` does it:
//! the scheme's own variable (`https_proxy` for https URLs, `http_proxy` for
//! http, then `all_proxy`; lowercase first), and `no_proxy` honoured ---
//! `*`, host names and domain suffixes, IP literals and CIDR ranges, optional
//! `:port`. Shared by the harness's model client and the built-in web tools.

use std::net::IpAddr;

fn env(name: &str) -> Option<String> {
    std::env::var(name.to_lowercase()).ok().filter(|v| !v.is_empty())
        .or_else(|| std::env::var(name.to_uppercase()).ok().filter(|v| !v.is_empty()))
}

/// (scheme, host, port) of an absolute URL
pub fn url_parts(url: &str) -> Option<(String, String, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_lowercase();
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);
    let (host, port) = if let Some(r) = hostport.strip_prefix('[') {
        let (h, after) = r.split_once(']')?;
        (h.to_string(), after.strip_prefix(':').and_then(|p| p.parse().ok()))
    } else {
        match hostport.rsplit_once(':') {
            Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => (h.to_string(), p.parse().ok()),
            _ => (hostport.to_string(), None),
        }
    };
    let default = if scheme == "https" { 443 } else { 80 };
    Some((scheme, host.to_lowercase(), port.unwrap_or(default)))
}

fn in_cidr(ip: IpAddr, cidr: &str) -> bool {
    let Some((net, bits)) = cidr.split_once('/') else { return false };
    let (Ok(net), Ok(bits)) = (net.parse::<IpAddr>(), bits.parse::<u32>()) else { return false };
    match (ip, net) {
        (IpAddr::V4(a), IpAddr::V4(n)) if bits <= 32 => {
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
            u32::from(a) & mask == u32::from(n) & mask
        }
        (IpAddr::V6(a), IpAddr::V6(n)) if bits <= 128 => {
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
            u128::from(a) & mask == u128::from(n) & mask
        }
        _ => false,
    }
}

/// does `no_proxy` exempt this host:port?
pub fn bypasses_proxy(host: &str, port: u16, no_proxy: &str) -> bool {
    let host = host.trim_end_matches('.').to_lowercase();
    let ip = host.parse::<IpAddr>().ok();
    for entry in no_proxy.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        if entry == "*" {
            return true;
        }
        if let Some(ip) = ip {
            if entry.contains('/') {
                if in_cidr(ip, entry) {
                    return true;
                }
                continue;
            }
            if entry.parse::<IpAddr>().ok() == Some(ip) {
                return true;
            }
        }
        let (name, entry_port) = match entry.rsplit_once(':') {
            Some((n, p)) if !n.contains(':') && p.chars().all(|c| c.is_ascii_digit()) => (n, p.parse::<u16>().ok()),
            _ => (entry, None),
        };
        if entry_port.is_some_and(|p| p != port) {
            continue;
        }
        let name = name.trim_start_matches('.').to_lowercase();
        if host == name || host.ends_with(&format!(".{name}")) {
            return true;
        }
    }
    false
}

/// the proxy URL a request to `url` should go through, if any
pub fn proxy_for(url: &str) -> Option<String> {
    let (scheme, host, port) = url_parts(url)?;
    if env("no_proxy").is_some_and(|np| bypasses_proxy(&host, port, &np)) {
        return None;
    }
    env(&format!("{scheme}_proxy")).or_else(|| env("all_proxy"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection() {
        let np = "localhost,127.0.0.0/8,::1,.example.com,api.x.org:8443";
        assert!(bypasses_proxy("localhost", 80, np));
        assert!(bypasses_proxy("127.0.0.5", 80, np));
        assert!(bypasses_proxy("a.example.com", 443, np));
        assert!(bypasses_proxy("example.com", 443, np));
        assert!(bypasses_proxy("api.x.org", 8443, np));
        assert!(!bypasses_proxy("api.x.org", 443, np));
        assert!(!bypasses_proxy("10.0.0.1", 80, np));
        assert!(bypasses_proxy("anything", 1, "*"));
        assert_eq!(url_parts("HTTPS://user@Example.COM:8443/p"), Some(("https".into(), "example.com".into(), 8443)));
        assert_eq!(url_parts("http://[::1]/"), Some(("http".into(), "::1".into(), 80)));
    }
}
