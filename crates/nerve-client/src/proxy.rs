//! The system's proxy, for a daemon on another machine. Loopback never goes
//! through one.

use std::sync::LazyLock;

use base64::Engine as _;
use hyper_util::client::proxy::matcher::Matcher;

/// An `http://` proxy to reach a URL through.
pub(crate) struct Proxy {
    pub host: String,
    pub port: u16,
    pub user: Option<(String, String)>,
}

impl Proxy {
    /// The `Proxy-Authorization` header's value.
    pub fn authorization(&self) -> Option<String> {
        let (name, password) = self.user.as_ref()?;
        let encoded =
            base64::engine::general_purpose::STANDARD.encode(format!("{name}:{password}"));
        Some(format!("Basic {encoded}"))
    }
}

/// The proxy the system names for `url` (an `http` or `https` URL).
pub(crate) fn for_url(url: &str) -> Option<Proxy> {
    static SYSTEM: LazyLock<Matcher> = LazyLock::new(Matcher::from_system);
    let uri: ureq::http::Uri = url.parse().ok()?;
    if is_loopback(uri.host()?) {
        return None;
    }
    let proxy = SYSTEM.intercept(&uri)?;
    // Only plain HTTP proxies are spoken to.
    if proxy.uri().scheme_str() != Some("http") {
        tracing::warn!("ignoring a system proxy that is not http://");
        return None;
    }
    let user = proxy.basic_auth().and_then(|header| {
        let encoded = header.to_str().ok()?.strip_prefix("Basic ")?;
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .ok()?;
        let text = String::from_utf8(decoded).ok()?;
        let (name, password) = text.split_once(':')?;
        Some((name.to_string(), password.to_string()))
    });
    Some(Proxy {
        host: proxy.uri().host()?.to_string(),
        port: proxy.uri().port_u16().unwrap_or(80),
        user,
    })
}

pub(crate) fn is_loopback(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}
