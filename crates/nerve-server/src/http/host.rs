//! Host names and the Host allowlist against DNS rebinding, on every route and
//! upgrade. Ports are ignored: only the name can be chosen by an attacker.

use std::net::IpAddr;
use std::sync::Arc;

/// Lowercase host name without port, IPv6 brackets or trailing dot.
pub fn normalize_hostname(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    let host = if let Some(rest) = lower.strip_prefix('[') {
        rest.split(']').next().unwrap_or_default()
    } else if lower.find(':') == lower.rfind(':') {
        lower.split(':').next().unwrap_or_default()
    } else {
        lower.as_str()
    };
    host.strip_suffix('.').unwrap_or(host).to_owned()
}

/// An address without brackets, zone id or IPv4 mapping.
pub fn normalize_address(address: &str) -> String {
    let mut value = address.trim().to_lowercase();
    if let Some(rest) = value.strip_prefix('[')
        && let Some((inner, _)) = rest.split_once(']')
    {
        value = inner.to_owned();
    }
    if let Some(zone) = value.find('%') {
        value.truncate(zone);
    }
    match value.strip_prefix("::ffff:") {
        Some(mapped) if mapped.parse::<std::net::Ipv4Addr>().is_ok() => mapped.to_owned(),
        _ => value,
    }
}

/// Whether an address (not a name) is loopback.
pub fn is_loopback_address(address: &str) -> bool {
    normalize_address(address)
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
}

/// Exact loopback names and literals; `127.evil.example` is a DNS name.
fn is_loopback_name(host: &str) -> bool {
    host == "localhost" || is_loopback_address(host)
}

pub fn is_wildcard_host(host: &str) -> bool {
    host == "0.0.0.0" || host == "::"
}

/// Names that only the running server knows: they can change while it serves.
pub trait HostSources: Send + Sync {
    /// `network.publicUrl`'s host.
    fn public_host(&self) -> Option<String> {
        None
    }
    /// The private tunnel's host, while it is on.
    fn tunnel_host(&self) -> Option<String> {
        None
    }
    /// The hosts the mobile HTTPS certificate covers.
    fn certificate_hosts(&self) -> Vec<String> {
        Vec::new()
    }
}

/// No tunnel, certificate or public URL.
pub struct NoHostSources;
impl HostSources for NoHostSources {}

type Addresses = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

pub struct HostAllowlist {
    /// The address the daemon is bound to.
    bound: String,
    configured: Vec<String>,
    sources: Arc<dyn HostSources>,
    addresses: Addresses,
}

impl HostAllowlist {
    /// `configured` is `NERVE_ALLOWED_HOSTS`.
    pub fn new(bound: &str, configured: &str, sources: Arc<dyn HostSources>) -> Self {
        HostAllowlist {
            bound: bound.to_owned(),
            configured: configured
                .split(',')
                .map(normalize_hostname)
                .filter(|host| !host.is_empty())
                .collect(),
            sources,
            addresses: Arc::new(interface_addresses),
        }
    }

    pub fn with_addresses(mut self, addresses: Vec<String>) -> Self {
        self.addresses = Arc::new(move || addresses.clone());
        self
    }

    pub fn allows(&self, host_header: &str, via_tunnel: bool) -> bool {
        let host = normalize_hostname(host_header);
        if host.is_empty() {
            return false;
        }
        let is = |other: &str| normalize_hostname(other) == host;
        let tunnel = self.sources.tunnel_host();
        // The tunnel listener answers to the tunnel host only.
        if via_tunnel {
            return tunnel.as_deref().is_some_and(is);
        }
        is_loopback_name(&host)
            || self.configured.contains(&host)
            || self.sources.public_host().as_deref().is_some_and(is)
            || tunnel.as_deref().is_some_and(is)
            || self.sources.certificate_hosts().iter().any(|name| is(name))
            || if is_wildcard_host(&self.bound) {
                (self.addresses)().contains(&host)
            } else {
                is(&self.bound)
            }
    }
}

fn interface_addresses() -> Vec<String> {
    match if_addrs::get_if_addrs() {
        Ok(interfaces) => interfaces
            .iter()
            .map(|interface| interface.ip().to_string())
            .collect(),
        Err(error) => {
            tracing::warn!(%error, "cannot read the network interfaces");
            Vec::new()
        }
    }
}

#[cfg(test)]
#[path = "tests/host.rs"]
mod tests;
