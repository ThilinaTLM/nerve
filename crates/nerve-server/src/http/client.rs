//! Who a request came from: the peer, or what a trusted proxy or the private
//! tunnel says. Forwarding headers from anyone else only remove privileges.

use std::net::IpAddr;
use std::sync::Arc;

use axum::http::{HeaderMap, header};
use ipnet::IpNet;

use super::host::{is_loopback_address, normalize_address, normalize_hostname};

/// How a connection arrived, set by the listener.
#[derive(Debug, Clone, Default)]
pub struct ConnInfo {
    pub peer: Option<IpAddr>,
    pub tls: bool,
    pub via_tunnel: bool,
    /// The app's public key, which iroh verified.
    pub iroh_key: Option<Arc<str>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientInfo {
    pub ip: String,
    pub loopback_peer: bool,
    pub secure: bool,
    /// The effective Host.
    pub host: String,
    /// The origin browsers see for this request.
    pub origin: String,
    /// Device credentials may travel here: TLS, or plain loopback that nobody forwards.
    pub transport_ok: bool,
    /// May present the local token: loopback peer and host, no forwarding.
    pub local_eligible: bool,
    pub via_tunnel: bool,
    pub iroh_key: Option<Arc<str>>,
}

/// Proxy peers that may be believed: addresses and CIDR ranges. There is no
/// "trust the first hop" mode.
#[derive(Debug, Clone, Default)]
pub struct PeerMatcher(Vec<IpNet>);

#[derive(Debug, thiserror::Error)]
#[error("Invalid trusted proxy peer: {}", serde_json::Value::from(.0.as_str()))]
pub struct InvalidPeer(String);

impl PeerMatcher {
    pub fn new<S: AsRef<str>>(specs: &[S]) -> Result<Self, InvalidPeer> {
        specs
            .iter()
            .map(|spec| {
                let raw = spec.as_ref();
                let invalid = || InvalidPeer(raw.to_owned());
                let trimmed = raw.trim();
                let (address, prefix) = match trimmed.split_once('/') {
                    Some((address, prefix)) => (address, Some(prefix)),
                    None => (trimmed, None),
                };
                let ip: IpAddr = normalize_address(address).parse().map_err(|_| invalid())?;
                let max = if ip.is_ipv4() { 32 } else { 128 };
                let bits = match prefix {
                    None => max,
                    Some(prefix) if prefix.bytes().all(|b| b.is_ascii_digit()) => {
                        prefix.parse().map_err(|_| invalid())?
                    }
                    Some(_) => return Err(invalid()),
                };
                IpNet::new(ip, bits).map_err(|_| invalid())
            })
            .collect::<Result<_, _>>()
            .map(PeerMatcher)
    }

    pub fn matches(&self, address: &str) -> bool {
        normalize_address(address)
            .parse::<IpAddr>()
            .is_ok_and(|ip| self.0.iter().any(|net| net.contains(&ip)))
    }
}

/// The configured facts client resolution needs.
#[derive(Debug, Clone, Default)]
pub struct ClientResolution {
    pub public_url: Option<url::Url>,
    pub trusted_peers: PeerMatcher,
    /// The private tunnel's origin while it is on.
    pub tunnel_origin: Option<String>,
}

const FORWARDING_HEADERS: [&str; 6] = [
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
    "x-forwarded-port",
    "x-real-ip",
    "forwarded",
];

/// All values of a header joined, as the Fetch `Headers` reads them.
pub fn header_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let values: Vec<_> = headers
        .get_all(name)
        .iter()
        .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
        .collect();
    (!values.is_empty()).then(|| values.join(", "))
}

fn first(value: Option<String>) -> String {
    value
        .and_then(|value| value.split(',').next().map(|first| first.trim().to_owned()))
        .unwrap_or_default()
}

/// The rightmost address in the chain that is not itself a trusted proxy.
fn forwarded_client(chain: &str, peer: &str, trusted: &PeerMatcher) -> String {
    let hops: Vec<String> = chain
        .split(',')
        .map(normalize_address)
        .filter(|hop| !hop.is_empty())
        .collect();
    hops.iter()
        .rev()
        .find(|hop| !trusted.matches(hop))
        .or_else(|| hops.first())
        .cloned()
        .unwrap_or_else(|| peer.to_owned())
}

pub fn resolve(headers: &HeaderMap, conn: ConnInfo, config: &ClientResolution) -> ClientInfo {
    let peer = conn
        .peer
        .map(|ip| normalize_address(&ip.to_string()))
        .unwrap_or_default();
    let loopback_peer = is_loopback_address(&peer);
    let host_header = header_value(headers, header::HOST.as_str());

    if let Some(key) = conn.iroh_key {
        let host = host_header.unwrap_or_default();
        return ClientInfo {
            // There is no address to trust: the key stands for the app.
            ip: format!("iroh:{}", key.get(..16).unwrap_or(&key)),
            loopback_peer: false,
            secure: true,
            origin: format!("https://{host}"),
            host,
            transport_ok: true,
            local_eligible: false,
            via_tunnel: false,
            iroh_key: Some(key),
        };
    }

    if conn.via_tunnel {
        // The peer is the tunnel daemon on loopback: the client is remote.
        let host = host_header.unwrap_or_default();
        let appended = header_value(headers, "x-forwarded-for")
            .and_then(|chain| chain.rsplit(',').next().map(normalize_address))
            .filter(|ip| !ip.is_empty());
        let origin = config
            .tunnel_origin
            .clone()
            .unwrap_or_else(|| format!("https://{host}"));
        return ClientInfo {
            ip: appended.unwrap_or(peer),
            loopback_peer,
            secure: true,
            host,
            origin,
            transport_ok: true,
            local_eligible: false,
            via_tunnel: true,
            iroh_key: None,
        };
    }

    let forwarded = FORWARDING_HEADERS
        .iter()
        .any(|name| headers.contains_key(*name));
    let trusted = config.public_url.is_some() && config.trusted_peers.matches(&peer);
    let ip = if trusted {
        let chain = header_value(headers, "x-forwarded-for").unwrap_or_default();
        Some(forwarded_client(&chain, &peer, &config.trusted_peers))
            .filter(|ip| !ip.is_empty())
            .unwrap_or_else(|| peer.clone())
    } else {
        peer.clone()
    };
    let secure = conn.tls
        || trusted
            && first(header_value(headers, "x-forwarded-proto")).eq_ignore_ascii_case("https");
    let own_host = host_header.unwrap_or_default();
    let forwarded_host = trusted
        .then(|| first(header_value(headers, "x-forwarded-host")))
        .filter(|host| !host.is_empty());
    let host = forwarded_host.unwrap_or_else(|| own_host.clone());
    let origin = match &config.public_url {
        Some(public) if trusted => public.origin().ascii_serialization(),
        _ => format!("{}://{own_host}", if conn.tls { "https" } else { "http" }),
    };
    let name = normalize_hostname(&host);
    let loopback_host = name == "localhost" || is_loopback_address(&name);
    ClientInfo {
        ip,
        loopback_peer,
        secure,
        host,
        origin,
        transport_ok: secure || loopback_peer && !forwarded,
        local_eligible: loopback_peer && loopback_host && !forwarded,
        via_tunnel: false,
        iroh_key: None,
    }
}

#[cfg(test)]
#[path = "tests/client.rs"]
mod tests;
