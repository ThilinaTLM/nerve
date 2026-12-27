//! The address guard: only public `http` and `https` destinations, unless the caller
//! allows the private network.
//!
//! Checking a URL is not enough on its own: the name can resolve differently when the
//! connection is made. The HTTP client must take its addresses from [`UrlGuard::resolve`]
//! and connect to nothing else.

use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{Value, json};
use url::Url;

type Lookup = Pin<Box<dyn Future<Output = std::io::Result<Vec<String>>> + Send>>;

/// Turns a host name into the addresses it has, as text.
pub type Resolver = Arc<dyn Fn(String) -> Lookup + Send + Sync>;

const DENIED_MESSAGE: &str =
    "Private, local, link-local, and metadata network destinations are blocked by host policy.";

#[derive(Debug, thiserror::Error)]
pub enum GuardError {
    #[error("URL is invalid.")]
    InvalidUrl,
    #[error("Only HTTP and HTTPS URLs are supported.")]
    UnsupportedProtocol,
    #[error("URLs containing credentials are not allowed.")]
    Credentials,
    /// `details` names the origin (URL check) or the host name (connect time).
    #[error("{DENIED_MESSAGE}")]
    PrivateNetwork { details: Value },
    #[error("getaddrinfo ENOTFOUND {hostname}")]
    Resolve {
        hostname: String,
        source: std::io::Error,
    },
}

impl GuardError {
    /// The tool error code, absent for a failed name lookup.
    pub fn code(&self) -> Option<&'static str> {
        match self {
            Self::InvalidUrl => Some("WEB_FETCH_INVALID_URL"),
            Self::UnsupportedProtocol => Some("WEB_FETCH_UNSUPPORTED_PROTOCOL"),
            Self::Credentials => Some("WEB_FETCH_URL_CREDENTIALS_DENIED"),
            Self::PrivateNetwork { .. } => Some("WEB_FETCH_PRIVATE_NETWORK_DENIED"),
            Self::Resolve { .. } => None,
        }
    }
}

#[derive(Clone)]
pub struct UrlGuard {
    resolver: Resolver,
}

impl Default for UrlGuard {
    /// The guard with the system's name lookup.
    fn default() -> Self {
        Self::new(Arc::new(|hostname: String| -> Lookup {
            Box::pin(async move {
                let found = tokio::net::lookup_host((hostname, 0)).await?;
                Ok(found.map(|address| address.ip().to_string()).collect())
            })
        }))
    }
}

impl UrlGuard {
    pub fn new(resolver: Resolver) -> Self {
        Self { resolver }
    }

    /// Checks a URL before a request, and each redirect target before following it.
    pub async fn check(&self, raw: &str, allow_private: bool) -> Result<Url, GuardError> {
        let url = Url::parse(raw).map_err(|_| GuardError::InvalidUrl)?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(GuardError::UnsupportedProtocol);
        }
        if !url.username().is_empty() || url.password().is_some_and(|p| !p.is_empty()) {
            return Err(GuardError::Credentials);
        }
        if allow_private {
            return Ok(url);
        }
        let denied = || GuardError::PrivateNetwork {
            details: json!({ "origin": url.origin().ascii_serialization() }),
        };
        // IPv6 literals keep their brackets in the host.
        let host = url.host_str().unwrap_or_default().to_lowercase();
        let host = host
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
            .unwrap_or(&host);
        let host = host.strip_suffix('.').unwrap_or(host);
        if host == "localhost" || host.ends_with(".localhost") || host == "metadata.google.internal"
        {
            return Err(denied());
        }
        let addresses = if host.parse::<IpAddr>().is_ok() {
            vec![host.to_owned()]
        } else {
            self.lookup(host).await?
        };
        if addresses.is_empty() || addresses.iter().any(|a| is_non_public_address(a)) {
            return Err(denied());
        }
        Ok(url)
    }

    /// The addresses a connection to `hostname` may use: all of them public, or an error.
    pub async fn resolve(&self, hostname: &str) -> Result<Vec<IpAddr>, GuardError> {
        let addresses = self.lookup(hostname).await?;
        let public: Option<Vec<IpAddr>> = addresses
            .iter()
            .map(|a| a.parse().ok().filter(|_| !is_non_public_address(a)))
            .collect();
        match public {
            Some(public) if !public.is_empty() => Ok(public),
            _ => Err(GuardError::PrivateNetwork {
                details: json!({ "hostname": hostname }),
            }),
        }
    }

    async fn lookup(&self, hostname: &str) -> Result<Vec<String>, GuardError> {
        (self.resolver)(hostname.to_owned())
            .await
            .map_err(|source| GuardError::Resolve {
                hostname: hostname.to_owned(),
                source,
            })
    }
}

/// Whether an address is private, local or reserved. Text that is no address counts too.
pub fn is_non_public_address(address: &str) -> bool {
    let address = address.split('%').next().unwrap_or(address);
    match address.parse() {
        Ok(IpAddr::V4(v4)) => is_non_public_v4(v4),
        Ok(IpAddr::V6(v6)) => is_non_public_v6(v6),
        Err(_) => true,
    }
}

fn is_non_public_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    matches!(a, 0 | 10 | 127 | 224..)
        || (a == 100 && (64..=127).contains(&b))
        || (a == 169 && b == 254)
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && (b == 0 || b == 168))
        || (a == 192 && b == 88 && c == 99)
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
}

fn is_non_public_v6(address: Ipv6Addr) -> bool {
    let [g0, g1, g2, g3, g4, g5, g6, g7] = address.segments();
    let embedded = |high: u16, low: u16| {
        is_non_public_v4(Ipv4Addr::from((u32::from(high) << 16) | u32::from(low)))
    };
    // ::, ::1, IPv4-compatible ::/96 and IPv4-mapped ::ffff:0:0/96.
    if [g0, g1, g2, g3, g4] == [0; 5] {
        if g5 == 0 && g6 == 0 && g7 <= 1 {
            return true;
        }
        if g5 == 0xffff || g5 == 0 {
            return embedded(g6, g7);
        }
    }
    // NAT64 64:ff9b::/96 (embedded v4) and local-use 64:ff9b:1::/48.
    if g0 == 0x64 && g1 == 0xff9b {
        if g2 == 1 {
            return true;
        }
        if [g2, g3, g4, g5] == [0; 4] {
            return embedded(g6, g7);
        }
    }
    // 6to4 2002::/16 embeds the v4 address in bits 16-47.
    if g0 == 0x2002 {
        return embedded(g1, g2);
    }
    // Teredo 2001::/32 (embeds server and obfuscated client v4).
    if g0 == 0x2001 && g1 == 0 {
        return true;
    }
    (g0 & 0xfe00) == 0xfc00
        || (g0 & 0xffc0) == 0xfe80
        || (g0 & 0xff00) == 0xff00
        || (g0 == 0x2001 && g1 == 2)
        || (g0 == 0x2001 && g1 == 0xdb8)
        || (g0 == 0x3fff && g1 < 0x1000)
}

#[cfg(test)]
#[path = "tests/guard.rs"]
mod tests;
