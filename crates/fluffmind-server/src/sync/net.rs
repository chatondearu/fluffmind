//! Where a sync target may connect (ADR-031 § 3, PRD-050 Q11a), and the HTTP client every
//! network backend uses.
//!
//! - **Open** (solo, and a team admin): `https` to any host (a LAN NAS included), `http` to a
//!   literal loopback IP only.
//! - **Guarded** (team mode, the origin last saved by a non-admin owner, or by hand): `https`
//!   only, and never to a loopback, private, link-local, unspecified, shared (`100.64.0.0/10`),
//!   benchmarking (`198.18.0.0/15`), reserved (`240.0.0.0/4`, broadcast included), unique-local
//!   (`fc00::/7`) or local-use NAT64 (`64:ff9b:1::/48`) address, nor such an IPv4 address in an
//!   IPv4-mapped, IPv4-compatible, NAT64 (`64:ff9b::/96`) or 6to4 (`2002::/16`) form.
//!   A literal IP is checked here; a host name is checked on the addresses its lookup gives the
//!   connection (`Guard`), so what is checked is what is connected to. An origin an admin lists in
//!   `[sync] allowed_origins` of `fluffmind.toml` lifts the address check, never the `https` one.
//!
//! The client follows no redirect and uses no proxy (one more host seeing the credentials).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::Url;

use crate::auth::Store;
use crate::config::SyncTarget;
use crate::modules::{FieldType, ModuleSpec};
use crate::server::AppState;

/// The rule a target's requests follow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rule {
    Open,
    /// `allowed`: the origins (`scheme://host[:port]`) an admin listed.
    Guarded {
        allowed: Vec<String>,
    },
}

impl Default for Rule {
    /// The strict rule: a target whose rule nobody recorded.
    fn default() -> Self {
        Self::Guarded {
            allowed: Vec::new(),
        }
    }
}

const USER_AGENT: &str = concat!("FluffMind/", env!("CARGO_PKG_VERSION"));

/// The rule of a URL saved by this caller: open in solo mode and for a team admin.
pub(crate) fn caller_rule(state: &AppState, admin: bool) -> Rule {
    if state.team.is_none() || admin {
        return Rule::Open;
    }
    let allowed = state
        .data_dir()
        .map(|dir| {
            crate::config::load_sync_origins(dir)
                .inspect_err(|e| eprintln!("sync allowed_origins ignored: {e}"))
                .unwrap_or_default()
        })
        .unwrap_or_default();
    Rule::Guarded { allowed }
}

/// The rule of target `target`'s requests to `origin`: that of whoever last saved this origin
/// (none recorded, after a hand edit: a non-admin's).
pub(crate) fn rule_for(
    state: &AppState,
    store: &Store,
    vault: &str,
    target: &str,
    origin: &str,
) -> Rule {
    let recorded = store.sync_origin(vault, target).ok().flatten();
    let admin = recorded.is_some_and(|(o, admin)| admin && o == origin);
    caller_rule(state, admin)
}

/// An address a guarded target never reaches.
pub fn refused_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => refused_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = embedded_v4(v6) {
                return refused_v4(v4);
            }
            let s = v6.segments();
            v6.is_loopback()
                || v6.is_unspecified()
                // fe80::/10 link-local, fc00::/7 unique-local.
                || s[0] & 0xffc0 == 0xfe80
                || s[0] & 0xfe00 == 0xfc00
                // 64:ff9b:1::/48: local-use NAT64 (RFC 8215), a translator inside the network;
                // where it embeds the IPv4 address depends on the prefix length, so all of it.
                || s[..3] == [0x64, 0xff9b, 1]
        }
    }
}

fn refused_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        // 100.64.0.0/10: shared address space (carrier-grade NAT, Tailscale).
        || (a == 100 && (64..128).contains(&b))
        // 0.0.0.0/8 reaches this host on some systems.
        || a == 0
        // 198.18.0.0/15: benchmarking networks.
        || (a == 198 && (b == 18 || b == 19))
        // 240.0.0.0/4 reserved, 255.255.255.255 broadcast included.
        || a >= 240
}

fn v4_of(hi: u16, lo: u16) -> Ipv4Addr {
    Ipv4Addr::new((hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8)
}

/// The IPv4 address an IPv6 address carries: IPv4-mapped (`::ffff:a.b.c.d`), IPv4-compatible
/// (`::a.b.c.d`), well-known NAT64 (`64:ff9b::a.b.c.d`, RFC 6052) or 6to4 (`2002:aabb:ccdd::/48`).
fn embedded_v4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = ip.segments();
    match s[..6] {
        [0, 0, 0, 0, 0, 0xffff] | [0x64, 0xff9b, 0, 0, 0, 0] => Some(v4_of(s[6], s[7])),
        // `::` and `::1` are themselves, not IPv4-compatible forms.
        [0, 0, 0, 0, 0, 0] if s[6] != 0 => Some(v4_of(s[6], s[7])),
        [0x2002, ..] => Some(v4_of(s[1], s[2])),
        _ => None,
    }
}

/// Every `url` field of `target` under `rule` (saved, before a run, before Test connection).
pub(crate) fn check_target(
    spec: &ModuleSpec,
    target: &SyncTarget,
    rule: &Rule,
) -> Result<(), String> {
    for field in spec.schema.iter().filter(|f| f.kind == FieldType::Url) {
        let Some(text) = target.settings.get(field.name).and_then(|v| v.as_str()) else {
            continue;
        };
        let url = Url::parse(text).map_err(|_| format!("\"{}\" is not a URL", field.name))?;
        check_url(rule, &url).map_err(|e| format!("\"{}\": {e}", field.name))?;
    }
    Ok(())
}

/// The literal IP a URL names (`[::1]` included), `None` for a host name.
fn host_ip(url: &Url) -> Option<IpAddr> {
    let host = url.host_str()?;
    host.trim_start_matches('[')
        .trim_end_matches(']')
        .parse()
        .ok()
}

/// `url`'s origin is one an admin listed.
fn listed(rule: &Rule, url: &Url) -> bool {
    let origin = url.origin().ascii_serialization();
    matches!(rule, Rule::Guarded { allowed } if allowed.iter().any(|o| o.trim_end_matches('/') == origin))
}

/// Whether `rule` lets a target name `url` (checked when it is saved and before each run). A
/// guarded host name is checked again on the addresses it resolves to (`client`).
pub fn check_url(rule: &Rule, url: &Url) -> Result<(), String> {
    let ip = host_ip(url);
    match (rule, url.scheme()) {
        (_, "https") => {}
        (Rule::Open, "http") if ip.is_some_and(|ip| ip.is_loopback()) => {}
        (Rule::Open, _) => {
            return Err("Use an https:// address (http:// only to 127.0.0.1 or [::1])".into())
        }
        (Rule::Guarded { .. }, _) => return Err("Use an https:// address".into()),
    }
    if matches!(rule, Rule::Guarded { .. }) && !listed(rule, url) && ip.is_some_and(refused_ip) {
        return Err(internal(url.host_str().unwrap_or_default()));
    }
    Ok(())
}

fn internal(host: &str) -> String {
    format!(
        "{host} is a local or private address: only an admin can allow it (allowed_origins under [sync] in fluffmind.toml)"
    )
}

/// Keeps the addresses a guarded target may connect to; none left is a refusal.
pub fn allowed_addrs(host: &str, addrs: Vec<SocketAddr>) -> Result<Vec<SocketAddr>, String> {
    let kept: Vec<SocketAddr> = addrs.into_iter().filter(|a| !refused_ip(a.ip())).collect();
    match kept.is_empty() {
        true => Err(internal(host)),
        false => Ok(kept),
    }
}

/// The resolver of a guarded client: the system lookup, minus the refused addresses.
struct Guard;

impl Resolve for Guard {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let host = name.as_str().to_string();
            let found: Vec<SocketAddr> =
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            let kept = allowed_addrs(&host, found)?;
            Ok(Box::new(kept.into_iter()) as Addrs)
        })
    }
}

/// The HTTP client of a target that talks to `url`'s origin under `rule` (after `check_url`).
pub fn client(rule: &Rule, url: &Url) -> Result<reqwest::Client, String> {
    check_url(rule, url)?;
    // reqwest's rustls without its default provider (aws-lc-rs): ring, once per process.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60));
    if matches!(rule, Rule::Guarded { .. }) && !listed(rule, url) {
        builder = builder.dns_resolver(Arc::new(Guard));
    }
    builder
        .build()
        .map_err(|_| "The HTTP client does not start (TLS setup)".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn guarded(allowed: &[&str]) -> Rule {
        Rule::Guarded {
            allowed: allowed.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn the_refused_addresses() {
        let refused = [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.10",
            "169.254.169.254",
            "0.0.0.0",
            "100.64.0.1",
            "100.127.255.254",
            "::1",
            "::",
            "fe80::1",
            "fc00::1",
            "fd12:3456::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::127.0.0.1",
            "::192.168.0.1",
            "198.18.0.1",
            "198.19.255.254",
            "240.0.0.1",
            "255.255.255.255",
            "::ffff:198.18.0.1",
            // NAT64: well-known prefix around an internal IPv4, and the local-use prefix.
            "64:ff9b::127.0.0.1",
            "64:ff9b::10.0.0.1",
            "64:ff9b::a9fe:a9fe",
            "64:ff9b:1::1",
            "64:ff9b:1:a0b:c0d::",
            // 6to4 around an internal IPv4.
            "2002:7f00:1::1",
            "2002:c0a8:0101::1",
            "2002:a9fe:a9fe::",
        ];
        for ip in refused {
            assert!(refused_ip(ip.parse().unwrap()), "{ip} must be refused");
        }
        for ip in [
            "1.1.1.1",
            "100.128.0.1",
            "172.32.0.1",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
            "198.17.255.255",
            "198.20.0.1",
            "223.1.1.1",
            "64:ff9b::8.8.8.8",
            "64:ff9b:2::1",
            "2002:0808:0808::1",
        ] {
            assert!(!refused_ip(ip.parse().unwrap()), "{ip} must be allowed");
        }
    }

    #[test]
    fn urls_by_rule() {
        let open = Rule::Open;
        assert!(check_url(&open, &url("https://nas.local:5006/dav")).is_ok());
        assert!(check_url(&open, &url("https://192.168.1.10")).is_ok());
        assert!(check_url(&open, &url("http://127.0.0.1:9000")).is_ok());
        assert!(check_url(&open, &url("http://[::1]:9000")).is_ok());
        assert!(check_url(&open, &url("http://192.168.1.10:9000")).is_err());
        assert!(check_url(&open, &url("http://localhost:9000")).is_err());

        let team = guarded(&["https://minio.internal:9000"]);
        assert!(check_url(&team, &url("https://s3.example.com")).is_ok());
        assert!(check_url(&team, &url("http://127.0.0.1:9000")).is_err());
        assert!(check_url(&team, &url("https://127.0.0.1:9000")).is_err());
        assert!(check_url(&team, &url("https://[::ffff:10.0.0.1]")).is_err());
        assert!(check_url(&team, &url("https://10.0.0.5")).is_err());
        // A listed origin lifts the address check, not the https one, and only on its port.
        assert!(check_url(&team, &url("https://minio.internal:9000/b")).is_ok());
        let listed_ip = guarded(&["https://10.0.0.5:9000"]);
        assert!(check_url(&listed_ip, &url("https://10.0.0.5:9000")).is_ok());
        assert!(check_url(&listed_ip, &url("https://10.0.0.5:9001")).is_err());
        assert!(check_url(&guarded(&["http://10.0.0.5"]), &url("http://10.0.0.5")).is_err());
    }

    #[test]
    fn a_lookup_keeps_only_allowed_addresses() {
        let addr = |s: &str| s.parse::<SocketAddr>().unwrap();
        assert!(allowed_addrs("evil.example", vec![addr("127.0.0.1:0")]).is_err());
        assert_eq!(
            allowed_addrs(
                "mixed.example",
                vec![addr("10.0.0.1:0"), addr("93.184.215.14:0")]
            )
            .unwrap(),
            [addr("93.184.215.14:0")]
        );
    }

    // The address actually connected to: a name resolving to loopback never gets a connection.
    #[tokio::test]
    async fn a_guarded_client_never_connects_to_an_internal_address() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let target = url(&format!("https://localhost:{port}/"));
        let client = client(&Rule::default(), &target).unwrap();
        let error = client.get(target).send().await.unwrap_err();
        let chain = std::iter::successors(Some(&error as &dyn std::error::Error), |e| e.source())
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join(": ");
        assert!(chain.contains("local or private address"), "{chain}");
        // Nothing reached the listener.
        let accepted = tokio::time::timeout(Duration::from_millis(50), listener.accept()).await;
        assert!(accepted.is_err());
    }
}
