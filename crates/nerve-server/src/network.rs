//! The names and addresses that only the running server knows.

use std::sync::{Arc, OnceLock};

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
}

impl Network {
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
    fn certificate_hosts(&self) -> Vec<String> {
        self.lan
            .get()
            .map_or_else(Vec::new, |lan| lan.https.hosts.clone())
    }
}

impl ShareOrigins for Network {
    fn tunnel(&self) -> Option<String> {
        None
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
