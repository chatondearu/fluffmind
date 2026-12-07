//! Forward-auth (PLAN-043 R5b, ADR-021 D3): a reverse proxy (Authelia, Authentik, Tailscale
//! Serve, Coolify's Traefik with a forward-auth middleware) signs people in and names them
//! in a header. FluffMind believes that header only from the proxy's own addresses
//! (`trusted_proxies`, exact IPs or CIDRs, matched on the TCP peer). The gate removes it from
//! every request, so a spoofed header never reaches a handler or the legacy server.
//!
//! ```toml
//! [forward_auth]
//! header = "Remote-Email"              # the proxy's identity header
//! trusted_proxies = ["172.16.0.0/12"]  # the proxy's addresses; never 0.0.0.0/0
//! auto_create = false                  # team mode: make an account for an unknown email
//! ```
//!
//! Team mode matches the identity with an account's email; the solo lock (PIN or password)
//! opens for any identity the proxy vouches for (one owner). A trusted proxy also names the
//! client for the login limiter (`client_ip`, `X-Forwarded-For` read from the right).
//! Listing a loopback address trusts every program on this machine.

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, Request};
use axum::http::{Extensions, HeaderMap, HeaderName};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cidr {
    net: IpAddr,
    prefix: u8,
}

impl Cidr {
    /// `10.0.0.5` (one address) or `10.0.0.0/8`; a `/0` would trust everyone and is refused.
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad =
            || format!("trusted proxy \"{text}\" must be an IP address or a CIDR (10.0.0.0/8)");
        let (ip, prefix) = match text.trim().split_once('/') {
            Some((ip, prefix)) => (ip, Some(prefix)),
            None => (text.trim(), None),
        };
        let net: IpAddr = ip.parse().map_err(|_| bad())?;
        let net = net.to_canonical();
        let max = if net.is_ipv4() { 32 } else { 128 };
        let prefix = match prefix {
            None => max,
            Some(p) => p.parse::<u8>().ok().filter(|p| *p <= max).ok_or_else(bad)?,
        };
        if prefix == 0 {
            return Err(format!(
                "trusted proxy \"{text}\" would trust every address: list the proxy's own"
            ));
        }
        Ok(Self { net, prefix })
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.net, ip.to_canonical()) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => {
                let mask = u32::MAX << (32 - u32::from(self.prefix));
                u32::from(net) & mask == u32::from(ip) & mask
            }
            (IpAddr::V6(net), IpAddr::V6(ip)) => {
                let mask = u128::MAX << (128 - u32::from(self.prefix));
                u128::from(net) & mask == u128::from(ip) & mask
            }
            _ => false,
        }
    }
}

/// The `[forward_auth]` table of `fluffmind.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwardAuth {
    pub header: HeaderName,
    pub trusted: Vec<Cidr>,
    /// Team mode: an unknown email gets an account (no password, no grant) instead of a 403.
    pub auto_create: bool,
}

impl ForwardAuth {
    pub fn new(header: &str, trusted: &[String], auto_create: bool) -> Result<Self, String> {
        let header = HeaderName::from_bytes(header.trim().as_bytes())
            .map_err(|_| format!("[forward_auth] header \"{header}\" is no HTTP header name"))?;
        // The gate removes this header from every request: these would break the server.
        if [
            "cookie",
            "authorization",
            "host",
            "content-type",
            "content-length",
            "transfer-encoding",
            "connection",
            "origin",
            "x-forwarded-for",
        ]
        .contains(&header.as_str())
        {
            return Err(format!(
                "[forward_auth] header \"{header}\" cannot carry the identity: use the proxy's identity header (e.g. Remote-Email)"
            ));
        }
        if trusted.is_empty() {
            return Err("[forward_auth] trusted_proxies lists no address: name the proxy's".into());
        }
        let trusted = trusted
            .iter()
            .map(|t| Cidr::parse(t).map_err(|e| format!("[forward_auth] {e}")))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            header,
            trusted,
            auto_create,
        })
    }

    pub fn trusts(&self, ip: IpAddr) -> bool {
        self.trusted.iter().any(|cidr| cidr.contains(ip))
    }

    /// Removes the identity header from `request` and returns it when the TCP peer is a
    /// trusted proxy and it holds exactly one non-empty value.
    pub(crate) fn take_identity(&self, request: &mut Request) -> Option<String> {
        let trusted = peer(request.extensions()).is_some_and(|ip| self.trusts(ip));
        let values: Vec<_> = request
            .headers()
            .get_all(&self.header)
            .iter()
            .map(|v| v.to_str().map(|v| v.trim().to_string()))
            .collect();
        request.headers_mut().remove(&self.header);
        match values.as_slice() {
            [Ok(identity)] if trusted && !identity.is_empty() => Some(identity.clone()),
            _ => None,
        }
    }
}

/// The TCP peer (`into_make_service_with_connect_info`); none in tests that set no peer.
pub(crate) fn peer(extensions: &Extensions) -> Option<IpAddr> {
    extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip())
}

/// The client of a request, for the login limiter: the TCP peer, or behind a trusted proxy
/// the rightmost `X-Forwarded-For` address that is not a trusted proxy (the leftmost ones
/// are whatever the client wrote). An address that does not parse stops the walk; one with
/// a port (`1.2.3.4:5678`, `[2001:db8::1]:443`) counts as its address.
pub(crate) fn client_ip(
    forward: Option<&ForwardAuth>,
    extensions: &Extensions,
    headers: &HeaderMap,
) -> Option<IpAddr> {
    let mut client = peer(extensions)?;
    let Some(forward) = forward else {
        return Some(client);
    };
    let hops: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .collect();
    for hop in hops.iter().rev() {
        if !forward.trusts(client) {
            break;
        }
        match hop_ip(hop) {
            Some(ip) => client = ip,
            None => break,
        }
    }
    Some(client)
}

/// One `X-Forwarded-For` entry: an address, optionally bracketed (IPv6) or with a port.
fn hop_ip(hop: &str) -> Option<IpAddr> {
    let hop = hop.trim();
    hop.parse::<IpAddr>()
        .or_else(|_| hop.parse::<SocketAddr>().map(|s| s.ip()))
        .ok()
        .or_else(|| hop.strip_prefix('[')?.strip_suffix(']')?.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn cidrs_match_their_addresses_only() {
        let net = Cidr::parse("10.1.0.0/16").unwrap();
        assert!(net.contains(ip("10.1.200.3")));
        assert!(net.contains(ip("::ffff:10.1.0.1")), "IPv4-mapped");
        assert!(!net.contains(ip("10.2.0.1")));
        assert!(!net.contains(ip("::1")));
        let one = Cidr::parse("192.168.1.5").unwrap();
        assert!(one.contains(ip("192.168.1.5")) && !one.contains(ip("192.168.1.6")));
        let v6 = Cidr::parse("fd00::/8").unwrap();
        assert!(v6.contains(ip("fd12::1")) && !v6.contains(ip("fe80::1")));
        for bad in ["0.0.0.0/0", "::/0", "10.0.0.0/33", "proxy", "10.0.0.0/", ""] {
            assert!(Cidr::parse(bad).is_err(), "{bad}");
        }
    }

    fn forward() -> ForwardAuth {
        ForwardAuth::new("Remote-Email", &["10.0.0.2".into()], false).unwrap()
    }

    fn from(peer: &str, headers: &[(&str, &str)]) -> Request {
        let mut builder = Request::builder().uri("/");
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let mut request = builder.body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::new(ip(peer), 4000)));
        request
    }

    #[test]
    fn the_identity_counts_only_from_a_trusted_peer_and_is_always_removed() {
        let f = forward();
        let mut trusted = from("10.0.0.2", &[("remote-email", " ann@example.org ")]);
        assert_eq!(
            f.take_identity(&mut trusted).as_deref(),
            Some("ann@example.org")
        );
        assert!(trusted.headers().get("remote-email").is_none());

        let mut spoofed = from("10.0.0.3", &[("remote-email", "ann@example.org")]);
        assert_eq!(f.take_identity(&mut spoofed), None);
        assert!(spoofed.headers().get("remote-email").is_none(), "stripped");

        let mut no_peer = from("10.0.0.2", &[("remote-email", "ann@example.org")]);
        no_peer.extensions_mut().clear();
        assert_eq!(f.take_identity(&mut no_peer), None, "fail closed");

        let twice = &[("remote-email", "a@x.org"), ("remote-email", "b@x.org")];
        assert_eq!(f.take_identity(&mut from("10.0.0.2", twice)), None);
        let empty = &[("remote-email", " ")];
        assert_eq!(f.take_identity(&mut from("10.0.0.2", empty)), None);
    }

    #[test]
    fn forwarded_for_is_read_from_the_right_and_only_behind_a_trusted_proxy() {
        let f = ForwardAuth::new("Remote-User", &["10.0.0.0/24".into()], false).unwrap();
        let client = |peer: &str, xff: &str, forward: Option<&ForwardAuth>| {
            let request = from(peer, &[("x-forwarded-for", xff)]);
            client_ip(forward, request.extensions(), request.headers()).unwrap()
        };
        // The client wrote "1.1.1.1"; the proxy appended the real address.
        assert_eq!(
            client("10.0.0.2", "1.1.1.1, 203.0.113.9", Some(&f)),
            ip("203.0.113.9")
        );
        // Two trusted hops.
        assert_eq!(
            client("10.0.0.2", "203.0.113.9, 10.0.0.7", Some(&f)),
            ip("203.0.113.9")
        );
        // From an untrusted peer, or without [forward_auth], the header is ignored.
        assert_eq!(
            client("198.51.100.4", "203.0.113.9", Some(&f)),
            ip("198.51.100.4")
        );
        assert_eq!(client("10.0.0.2", "203.0.113.9", None), ip("10.0.0.2"));
        // Garbage stops the walk at the last trusted hop.
        assert_eq!(
            client("10.0.0.2", "203.0.113.9, junk", Some(&f)),
            ip("10.0.0.2")
        );
        // Entries with a port, or a bracketed IPv6, count as their address.
        assert_eq!(
            client("10.0.0.2", "203.0.113.9:5678", Some(&f)),
            ip("203.0.113.9")
        );
        assert_eq!(
            client("10.0.0.2", "198.51.100.1, 10.0.0.7:80", Some(&f)),
            ip("198.51.100.1"),
            "a trusted hop with a port does not stop the walk"
        );
        assert_eq!(
            client("10.0.0.2", "[2001:db8::9]:443", Some(&f)),
            ip("2001:db8::9")
        );
        assert_eq!(
            client("10.0.0.2", "[2001:db8::9]", Some(&f)),
            ip("2001:db8::9")
        );
        assert_eq!(
            client("10.0.0.2", "203.0.113.9:port", Some(&f)),
            ip("10.0.0.2")
        );
    }

    #[test]
    fn the_config_is_checked() {
        assert!(ForwardAuth::new("Remote User", &["10.0.0.2".into()], false).is_err());
        for name in [
            "Cookie",
            "authorization",
            "Host",
            "Content-Length",
            "Transfer-Encoding",
            "Connection",
            "Origin",
        ] {
            assert!(ForwardAuth::new(name, &["10.0.0.2".into()], false)
                .unwrap_err()
                .contains("cannot carry the identity"));
        }
        assert!(ForwardAuth::new("Remote-User", &[], false)
            .unwrap_err()
            .contains("trusted_proxies"));
        assert!(
            ForwardAuth::new("Remote-User", &["0.0.0.0/0".into()], false)
                .unwrap_err()
                .contains("every address")
        );
    }
}
