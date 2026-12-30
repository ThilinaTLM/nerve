//! Access for the desktop and Android apps over iroh, with nothing to install on
//! either side. Only paired apps get a connection; their requests then pass the
//! same gate as all others.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex, PoisonError};
use std::time::Duration;

use nerve_config::home::HomeSettings;
use nerve_contracts::IrohStatus;
use nerve_iroh::{Listener, SecretKey};
use nerve_protocol::ports::NoticeSink;
use nerve_storage::files::{self, Durability, WriteOptions};
use serde_json::json;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::access::service::AccessService;
use crate::http::app::Front;
use crate::http::client::ConnInfo;
use crate::http::listener;
use crate::network::Network;
use crate::ws::hub::Hub;

/// How long reaching a relay may take before it is reported as a problem.
const ONLINE: Duration = Duration::from_secs(20);
/// Telling the apps goodbye must not hold up the shutdown.
const CLOSE: Duration = Duration::from_secs(3);

pub struct Parts {
    /// `secrets/iroh-key`: what the paired apps know this server by.
    pub key: PathBuf,
    pub front: Arc<Front>,
    pub network: Arc<Network>,
    pub access: Arc<AccessService>,
    pub hub: Arc<Hub>,
    pub settings: HomeSettings,
    pub stop: CancellationToken,
}

struct Running {
    listener: Listener,
    relay: Option<String>,
    stop: CancellationToken,
}

struct Inner {
    parts: Parts,
    status: StdMutex<IrohStatus>,
    running: Mutex<Option<Running>>,
}

#[derive(Clone)]
pub struct IrohService(Arc<Inner>);

/// Whether access is on, and the relay to use instead of the public ones.
fn wanted(settings: &HomeSettings) -> anyhow::Result<Option<Option<String>>> {
    let settings = serde_json::to_value(settings.current().settings()?)?;
    let iroh = &settings["application"]["network"]["iroh"];
    let relay = iroh["relayUrl"].as_str().map(str::to_owned);
    Ok((iroh["enabled"] == true).then_some(relay))
}

/// Reads the server's key, or makes one on first use. A damaged one is an error:
/// a new key would cut off every paired app.
async fn load_or_create(path: &Path) -> anyhow::Result<SecretKey> {
    match tokio::fs::read_to_string(path).await {
        Ok(text) => {
            SecretKey::parse(&text).ok_or_else(|| anyhow::anyhow!("{} is damaged.", path.display()))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let key = SecretKey::generate();
            let options = WriteOptions {
                mode: Some(0o600),
                durability: Durability::Directory,
            };
            files::atomic_write(path, format!("{}\n", key.to_hex()).into_bytes(), options).await?;
            Ok(key)
        }
        Err(error) => Err(error.into()),
    }
}

impl IrohService {
    pub fn new(parts: Parts) -> Self {
        Self(Arc::new(Inner {
            parts,
            status: StdMutex::new(IrohStatus::Off),
            running: Mutex::default(),
        }))
    }

    pub fn status(&self) -> IrohStatus {
        let status = self.0.status.lock();
        status.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Publishes `status`, unless the listener it describes was stopped.
    fn set(&self, status: IrohStatus, of: Option<&CancellationToken>) {
        let mut held = self.0.status.lock().unwrap_or_else(PoisonError::into_inner);
        if of.is_some_and(CancellationToken::is_cancelled) || *held == status {
            return;
        }
        let address = match &status {
            IrohStatus::Ready { address } => Some(address.clone()),
            _ => None,
        };
        self.0.parts.network.set_iroh_address(address);
        *held = status.clone();
        let hub = &self.0.parts.hub;
        hub.publish("access.iroh_changed", json!({ "status": status }));
    }

    /// Brings the listener in line with the saved settings, one call at a time.
    /// After a problem it starts again.
    pub async fn apply(&self) {
        let mut running = self.0.running.lock().await;
        if self.0.parts.stop.is_cancelled() {
            return;
        }
        let wanted = match wanted(&self.0.parts.settings) {
            Ok(wanted) => wanted,
            Err(error) => {
                tracing::warn!(%error, "cannot read the iroh settings");
                return;
            }
        };
        if let (Some(current), Some(relay)) = (&*running, &wanted)
            && current.relay == *relay
            && !matches!(self.status(), IrohStatus::Problem { .. })
        {
            return;
        }
        Self::end(running.take()).await;
        let Some(relay) = wanted else {
            return self.set(IrohStatus::Off, None);
        };
        self.set(IrohStatus::Starting, None);
        match self.start(relay).await {
            Ok(started) => *running = Some(started),
            Err(error) => {
                tracing::warn!(%error, "iroh access is unavailable");
                let detail = error.to_string();
                self.set(IrohStatus::Problem { detail }, None);
            }
        }
    }

    async fn start(&self, relay: Option<String>) -> anyhow::Result<Running> {
        let parts = &self.0.parts;
        let key = load_or_create(&parts.key).await?;
        let listener = Listener::bind(key, relay.as_deref()).await?;
        let stop = parts.stop.child_token();

        let (access, front, ends) = (parts.access.clone(), parts.front.clone(), stop.clone());
        let serving = listener.clone();
        tokio::spawn(async move {
            let admits = move |key: &str| access.admits_iroh_key(key);
            let accept = move |stream, key| {
                let conn = ConnInfo {
                    iroh_key: Some(key),
                    ..ConnInfo::default()
                };
                let connection =
                    listener::connection(stream, front.clone(), conn, ends.child_token());
                tokio::spawn(connection);
            };
            serving.serve(admits, accept).await;
        });

        let (service, watched, ends) = (self.clone(), listener.clone(), stop.clone());
        tokio::spawn(async move {
            let reach = async {
                if tokio::time::timeout(ONLINE, watched.online())
                    .await
                    .is_err()
                {
                    let detail = "No relay answered. Check this computer's internet connection.";
                    let detail = detail.to_owned();
                    service.set(IrohStatus::Problem { detail }, Some(&ends));
                    watched.online().await;
                }
                let address = watched.address().to_string();
                service.set(IrohStatus::Ready { address }, Some(&ends));
            };
            tokio::select! {
                () = ends.cancelled() => {}
                () = reach => {}
            }
        });
        Ok(Running {
            listener,
            relay,
            stop,
        })
    }

    async fn end(running: Option<Running>) {
        if let Some(running) = running {
            running.stop.cancel();
            let _ = tokio::time::timeout(CLOSE, running.listener.close()).await;
        }
    }

    pub async fn close(&self) {
        Self::end(self.0.running.lock().await.take()).await;
    }
}

#[cfg(test)]
#[path = "tests/iroh.rs"]
mod tests;
