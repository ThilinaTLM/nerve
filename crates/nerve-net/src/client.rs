//! The server's outgoing HTTP client, with the network rules the TypeScript server
//! got from Node: proxies only from `HTTP(S)_PROXY`, `NO_PROXY`, the system trust
//! store and `NODE_EXTRA_CA_CERTS`. OS proxy settings and `ALL_PROXY` are not read.
//! `NODE_TLS_REJECT_UNAUTHORIZED` is not honoured.

use std::sync::{Arc, OnceLock};

use reqwest::{Certificate, Client, ClientBuilder, Proxy, redirect};
use url::Url;

/// As Node's `fetch`.
const MAX_REDIRECTS: usize = 20;
const USER_AGENT: &str = "node";
const LOOPBACK: [&str; 3] = ["localhost", "127.0.0.1", "::1"];

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("Invalid proxy URL in {0}")]
    Proxy(&'static str),
    #[error("Could not build the HTTP client: {0}")]
    Build(String),
}

/// The proxy and certificate choices of one environment.
#[derive(Clone, Debug, Default)]
pub struct NetworkSettings {
    pub http_proxy: Option<String>,
    pub https_proxy: Option<String>,
    pub no_proxy: Vec<NoProxyEntry>,
    /// `NODE_USE_SYSTEM_CA` unset or `1`; otherwise only the bundled roots count.
    pub system_roots: bool,
    pub extra_ca_file: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoProxyEntry {
    host: String,
    port: Option<u16>,
}

impl NetworkSettings {
    pub fn from_env(env: impl Fn(&str) -> Option<String>) -> Self {
        let first = |names: &[&str]| {
            names
                .iter()
                .find_map(|name| env(name).filter(|value| !value.trim().is_empty()))
        };
        let proxied = match first(&["NODE_USE_ENV_PROXY"]) {
            Some(value) => value == "1",
            None => first(&[
                "HTTPS_PROXY",
                "https_proxy",
                "HTTP_PROXY",
                "http_proxy",
                "npm_config_https_proxy",
                "npm_config_http_proxy",
                "npm_config_proxy",
            ])
            .is_some(),
        };
        let http_proxy = proxied
            .then(|| first(&["http_proxy", "HTTP_PROXY"]))
            .flatten();
        let https_proxy = proxied
            .then(|| first(&["https_proxy", "HTTPS_PROXY"]))
            .flatten()
            .or_else(|| http_proxy.clone());
        let no_proxy = [
            "NO_PROXY",
            "no_proxy",
            "npm_config_noproxy",
            "npm_config_no_proxy",
        ]
        .iter()
        .filter_map(|name| env(name))
        .chain([LOOPBACK.join(",")])
        .flat_map(|list| {
            list.split([',', ' '])
                .filter_map(NoProxyEntry::parse)
                .collect::<Vec<_>>()
        })
        .collect();
        Self {
            http_proxy,
            https_proxy,
            no_proxy,
            system_roots: first(&["NODE_USE_SYSTEM_CA"]).is_none_or(|value| value == "1"),
            extra_ca_file: first(&["NODE_EXTRA_CA_CERTS"]),
        }
    }

    pub fn process() -> Self {
        Self::from_env(|name| std::env::var(name).ok())
    }

    /// The proxy a request to `url` goes through, if any.
    pub fn proxy_for(&self, url: &Url) -> Option<&str> {
        let proxy = match url.scheme() {
            "http" | "ws" => self.http_proxy.as_deref(),
            "https" | "wss" => self.https_proxy.as_deref(),
            _ => None,
        }?;
        let host = url
            .host_str()?
            .trim_matches(['[', ']'])
            .to_ascii_lowercase();
        let port = url.port_or_known_default();
        let excluded = self.no_proxy.iter().any(|entry| {
            entry.host == "*"
                || (entry.port.is_none_or(|wanted| Some(wanted) == port)
                    && (host == entry.host || host.ends_with(&format!(".{}", entry.host))))
        });
        (!excluded).then_some(proxy)
    }
}

impl NoProxyEntry {
    fn parse(entry: &str) -> Option<Self> {
        let entry = entry.trim();
        if entry.is_empty() {
            return None;
        }
        // `host:port`, but not a bare IPv6 address.
        let (host, port) = match entry.rsplit_once(':') {
            Some((host, port)) if !host.contains(':') || host.ends_with(']') => {
                match port.parse() {
                    Ok(port) => (host, Some(port)),
                    Err(_) => (entry, None),
                }
            }
            _ => (entry, None),
        };
        let host = host.trim_matches(['[', ']']);
        let host = if host == "*" {
            host
        } else {
            host.strip_prefix("*.")
                .or_else(|| host.strip_prefix('.'))
                .unwrap_or(host)
        };
        Some(Self {
            host: host.to_ascii_lowercase(),
            port,
        })
    }
}

/// A builder with the network rules applied. Callers add their own redirect policy,
/// resolver and timeouts.
pub fn builder_with(settings: NetworkSettings) -> Result<ClientBuilder, ClientError> {
    let mut builder = Client::builder()
        // Turns off reqwest's own reading of the environment and of OS settings.
        .no_proxy()
        .user_agent(USER_AGENT)
        .redirect(redirect::Policy::limited(MAX_REDIRECTS));

    let extra = settings
        .extra_ca_file
        .as_deref()
        // Node warns and goes on when the file cannot be read.
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|pem| Certificate::from_pem_bundle(&pem).ok())
        .unwrap_or_default();
    builder = if settings.system_roots {
        builder.tls_certs_merge(extra)
    } else {
        let bundled = webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .filter_map(|der| Certificate::from_der(der).ok());
        builder.tls_certs_only(bundled.chain(extra))
    };

    for (name, value) in [
        ("HTTP_PROXY", &settings.http_proxy),
        ("HTTPS_PROXY", &settings.https_proxy),
    ] {
        if let Some(value) = value
            && Proxy::all(value.as_str()).is_err()
        {
            return Err(ClientError::Proxy(name));
        }
    }
    if settings.http_proxy.is_some() || settings.https_proxy.is_some() {
        let settings = Arc::new(settings);
        builder = builder.proxy(Proxy::custom(move |url| {
            settings.proxy_for(url).map(str::to_string)
        }));
    }
    Ok(builder)
}

/// A builder for this process's environment.
pub fn builder() -> Result<ClientBuilder, ClientError> {
    builder_with(NetworkSettings::process())
}

/// The shared client. The environment is read on first use.
pub fn client() -> Result<Client, ClientError> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client.clone());
    }
    let client = builder()?
        .build()
        .map_err(|error| ClientError::Build(error.to_string()))?;
    Ok(CLIENT.get_or_init(|| client).clone())
}

#[cfg(test)]
#[path = "tests/client.rs"]
mod tests;
