//! The HTTPS origins another device can open, one per network, best first.
//! Only addresses the certificate covers, so a network joined later appears
//! after a restart.

use std::net::{IpAddr, Ipv4Addr};

use nerve_contracts::PairingLinkKind;

use crate::access::service::ShareOrigin;
use crate::http::host::is_wildcard_host;

/// One interface address.
#[derive(Debug, Clone)]
pub struct Interface {
    pub name: String,
    pub address: Ipv4Addr,
}

/// The non-loopback IPv4 addresses of this machine.
pub fn interfaces() -> Vec<Interface> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|interface| !interface.is_loopback())
        .filter_map(|interface| match interface.ip() {
            IpAddr::V4(address) => Some(Interface {
                name: interface.name,
                address,
            }),
            IpAddr::V6(_) => None,
        })
        .collect()
}

/// Container and VM bridges: no other device sits behind them.
fn is_virtual(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    // Loopback by its whole name: Windows calls a real adapter
    // "Local Area Connection".
    let loopback = name
        .strip_prefix("lo")
        .is_some_and(|unit| unit.bytes().all(|byte| byte.is_ascii_digit()));
    loopback
        || ["br-", "docker", "veth", "virbr", "vmnet", "vboxnet"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// What the certificate should name: every address for a wildcard bind, private
/// physical ones first, otherwise the bound host.
pub fn certificate_hosts(bound: &str, interfaces: &[Interface]) -> Vec<String> {
    if !is_wildcard_host(bound) {
        return vec![bound.to_owned()];
    }
    let mut sorted: Vec<&Interface> = interfaces.iter().collect();
    sorted.sort_by_key(|i| match (i.address.is_private(), is_virtual(&i.name)) {
        (true, false) => 0,
        (true, true) => 1,
        (false, _) => 2,
    });
    let mut hosts: Vec<String> = Vec::new();
    for interface in sorted {
        let address = interface.address.to_string();
        if !hosts.contains(&address) {
            hosts.push(address);
        }
    }
    if hosts.is_empty() {
        hosts.push("localhost".to_owned());
    }
    hosts
}

/// The kinds in the order they are offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Network {
    Lan,
    Tailscale,
    Vpn,
    Other,
}

fn classify(address: &str, name: &str) -> Network {
    let name = name.to_ascii_lowercase();
    let parsed = address.parse::<Ipv4Addr>().ok();
    // Overlay addresses live in 100.64.0.0/10.
    let shared = parsed.is_some_and(|ip| ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64);
    if name.starts_with("tailscale") || shared {
        Network::Tailscale
    } else if ["wg", "tun", "tap", "utun", "ppp", "zt", "ipsec"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
    {
        Network::Vpn
    } else if parsed.is_some_and(|ip| ip.is_private()) {
        Network::Lan
    } else {
        Network::Other
    }
}

pub struct Listening<'a> {
    pub bound: &'a str,
    pub http_port: u16,
    pub https_port: u16,
    pub certified: &'a [String],
}

pub fn origins(listening: &Listening<'_>, interfaces: &[Interface]) -> Vec<ShareOrigin> {
    let Listening {
        bound,
        http_port,
        https_port,
        certified,
    } = *listening;
    let wildcard = is_wildcard_host(bound);
    let certified = |address: &str| certified.iter().any(|host| host == address);
    let mut found: Vec<(String, &str, Network)> = Vec::new();
    for interface in interfaces {
        let address = interface.address.to_string();
        let offered = certified(&address)
            && (wildcard || address == bound)
            && !(wildcard && is_virtual(&interface.name))
            && !found.iter().any(|(known, ..)| *known == address);
        if offered {
            let kind = classify(&address, &interface.name);
            found.push((address, &interface.name, kind));
        }
    }
    let loopback = bound == "localhost" || crate::http::host::is_loopback_address(bound);
    if found.is_empty() && !wildcard && !loopback && certified(bound) {
        // Bound to a name, or an address no interface reports.
        found.push((bound.to_owned(), "", classify(bound, "")));
    }
    found.sort_by_key(|(_, _, kind)| *kind);
    found
        .iter()
        .map(|(address, name, network)| {
            let (kind, label) = match network {
                Network::Lan => (PairingLinkKind::Lan, "Local network"),
                Network::Tailscale => (PairingLinkKind::Tailscale, "Tailscale"),
                Network::Vpn => (PairingLinkKind::Vpn, "VPN"),
                Network::Other => (PairingLinkKind::Other, "Other network"),
            };
            let repeated = found.iter().filter(|(.., k)| k == network).count() > 1;
            let label = if repeated && !name.is_empty() {
                format!("{label} ({name})")
            } else {
                label.to_owned()
            };
            let host = if address.contains(':') && !address.starts_with('[') {
                format!("[{address}]")
            } else {
                address.clone()
            };
            ShareOrigin {
                kind,
                label,
                origin: format!("https://{host}:{https_port}"),
                setup_origin: Some(format!("http://{host}:{http_port}")),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/share.rs"]
mod tests;
