//! Access for the desktop and Android apps over iroh, with nothing to install on
//! either side. Only paired apps get a connection; their requests then pass the
//! same gate as all others.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use nerve_config::home::HomeSettings;
use nerve_contracts::{RemoteAccessMethod, RemoteAccessProblem, RemoteAccessState};
use nerve_iroh::{Listener, SecretKey};
use nerve_storage::files::{self, Durability, WriteOptions};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use super::{Board, Transport, network};
use crate::access::service::AccessService;
use crate::http::app::Front;
use crate::http::client::ConnInfo;
use crate::http::listener;
use crate::network::Network;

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
    pub board: Arc<Board>,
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
    status: StdMutex<RemoteAccessState>,
    running: Mutex<Option<Running>>,
}

#[derive(Clone)]
pub struct IrohService(Arc<Inner>);

fn failed(detail: String) -> RemoteAccessState {
    RemoteAccessState::Problem {
        problem: RemoteAccessProblem::CommandFailed { detail },
    }
}

/// The relay to use instead of the public ones.
fn relay(settings: &HomeSettings) -> anyhow::Result<Option<String>> {
    let network = network(settings)?;
    let relay = network["remoteAccess"]["iroh"]["relayUrl"].as_str();
    Ok(relay.map(str::to_owned))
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
            status: StdMutex::new(RemoteAccessState::Off),
            running: Mutex::default(),
        }))
    }

    pub fn status(&self) -> RemoteAccessState {
        let status = self.0.status.lock();
        status.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Publishes `status`, unless the listener it describes was stopped.
    fn set(&self, status: RemoteAccessState, of: Option<&CancellationToken>) {
        let mut held = self.0.status.lock().unwrap_or_else(PoisonError::into_inner);
        if of.is_some_and(CancellationToken::is_cancelled) || *held == status {
            return;
        }
        let address = match &status {
            RemoteAccessState::Ready { address } => Some(address.clone()),
            _ => None,
        };
        self.0.parts.network.set_iroh_address(address);
        *held = status.clone();
        let board = &self.0.parts.board;
        board.report(RemoteAccessMethod::Iroh, status);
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
                    service.set(failed(detail), Some(&ends));
                    watched.online().await;
                }
                let address = watched.address().to_string();
                service.set(RemoteAccessState::Ready { address }, Some(&ends));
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
}

#[async_trait]
impl Transport for IrohService {
    fn method(&self) -> RemoteAccessMethod {
        RemoteAccessMethod::Iroh
    }

    async fn apply(&self, on: bool) {
        let mut running = self.0.running.lock().await;
        if self.0.parts.stop.is_cancelled() {
            return;
        }
        if !on {
            Self::end(running.take()).await;
            return self.set(RemoteAccessState::Off, None);
        }
        let relay = match relay(&self.0.parts.settings) {
            Ok(relay) => relay,
            Err(error) => return self.set(failed(error.to_string()), None),
        };
        if let Some(current) = &*running
            && current.relay == relay
            && !matches!(self.status(), RemoteAccessState::Problem { .. })
        {
            return;
        }
        Self::end(running.take()).await;
        self.set(RemoteAccessState::Starting, None);
        match self.start(relay).await {
            Ok(started) => *running = Some(started),
            Err(error) => {
                tracing::warn!(%error, "iroh access is unavailable");
                self.set(failed(error.to_string()), None);
            }
        }
    }

    async fn close(&self) {
        Self::end(self.0.running.lock().await.take()).await;
    }
}

#[cfg(test)]
#[path = "tests/iroh.rs"]
mod tests;
