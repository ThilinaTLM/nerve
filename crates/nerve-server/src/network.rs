//! The names and addresses that only the running server knows.

use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use crate::access::service::{ShareOrigin, ShareOrigins};
use crate::http::host::HostSources;
use crate::http::routes::mobile::MobileHttps;
use crate::tls::share::{self, Listening};

struct Lan {
    https: Arc<MobileHttps>,
    bound: String,
}

/// Filled as listeners start; read by the host allowlist and pairing links.
#[derive(Default)]
pub struct Network {
    lan: OnceLock<Lan>,
    /// The private tunnel's origin while it serves requests.
    tunnel: RwLock<Option<String>>,
}

impl Network {
    pub fn set_tunnel_origin(&self, origin: Option<String>) {
        *self.tunnel.write().unwrap_or_else(PoisonError::into_inner) = origin;
    }

    pub fn tunnel_origin(&self) -> Option<String> {
        let origin = self.tunnel.read().unwrap_or_else(PoisonError::into_inner);
        origin.clone()
    }

    pub fn set_mobile_https(&self, bound: &str, https: Arc<MobileHttps>) {
        let _ = self.lan.set(Lan {
            https,
            bound: bound.to_owned(),
        });
    }

    pub fn mobile_https(&self) -> Option<Arc<MobileHttps>> {
        self.lan.get().map(|lan| lan.https.clone())
    }
}

impl HostSources for Network {
    fn tunnel_host(&self) -> Option<String> {
        let origin = url::Url::parse(&self.tunnel_origin()?).ok()?;
        origin.host_str().map(str::to_owned)
    }

    fn certificate_hosts(&self) -> Vec<String> {
        self.lan
            .get()
            .map_or_else(Vec::new, |lan| lan.https.hosts.clone())
    }
}

impl ShareOrigins for Network {
    fn tunnel(&self) -> Option<String> {
        self.tunnel_origin()
    }

    fn lan(&self) -> Vec<ShareOrigin> {
        self.lan.get().map_or_else(Vec::new, |lan| {
            share::origins(
                &Listening {
                    bound: &lan.bound,
                    http_port: lan.https.http_port,
                    https_port: lan.https.https_port,
                    certified: &lan.https.hosts,
                },
                &share::interfaces(),
            )
        })
    }
}
