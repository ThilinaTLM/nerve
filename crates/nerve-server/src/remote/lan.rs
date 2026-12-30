//! Access from the same network: HTTPS with Nerve's own certificate on every
//! interface. The same port answers plain HTTP with the page that installs the
//! certificate, and nothing else.

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex as StdMutex, PoisonError, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use nerve_compat::json::WholeNumber as _;
use nerve_config::home::HomeSettings;
use nerve_contracts::{RemoteAccessMethod, RemoteAccessProblem, RemoteAccessState};
use nerve_storage::lease::{DaemonFile, DaemonLease, MobileHttps as MobileHttpsFile};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;
use tokio_util::sync::CancellationToken;

use super::{Board, Transport, network};
use crate::http::app::Front;
use crate::http::client::ConnInfo;
use crate::http::host::is_loopback_address;
use crate::http::listener::{self, HEADER_TIMEOUT};
use crate::http::routes::mobile::{self, MobileHttps};
use crate::network::Network;
use crate::tls;

/// How often the machine's addresses are compared with the certificate's.
const REFRESH: Duration = Duration::from_secs(15);
const ANY: &str = "0.0.0.0";
/// The first byte of a TLS connection; no HTTP method starts with it.
const TLS_HANDSHAKE: u8 = 0x16;

pub struct Parts {
    pub home: PathBuf,
    pub front: Arc<Front>,
    pub network: Arc<Network>,
    pub board: Arc<Board>,
    pub settings: HomeSettings,
    /// Set by a flag or variable; the saved port otherwise.
    pub port: Option<u16>,
    /// The host and port of `--mobile-https`, which listens also while this method is off.
    pub always: Option<(String, u16)>,
    /// `daemon.json` names the address while it listens.
    pub lease: Arc<DaemonLease>,
    pub daemon_file: DaemonFile,
    pub stop: CancellationToken,
}

struct Running {
    host: String,
    port: u16,
    stop: CancellationToken,
    accepting: JoinHandle<()>,
}

struct Inner {
    parts: Parts,
    status: StdMutex<RemoteAccessState>,
    running: Mutex<Option<Running>>,
}

#[derive(Clone)]
pub struct Lan(Arc<Inner>);

fn failed(error: impl std::fmt::Display) -> RemoteAccessProblem {
    RemoteAccessProblem::CommandFailed {
        detail: error.to_string(),
    }
}

impl Lan {
    pub fn new(parts: Parts) -> Self {
        Self(Arc::new(Inner {
            parts,
            status: StdMutex::new(RemoteAccessState::Off),
            running: Mutex::default(),
        }))
    }

    fn set(&self, status: RemoteAccessState) {
        let mut held = self.0.status.lock().unwrap_or_else(PoisonError::into_inner);
        *held = status.clone();
        self.0.parts.board.report(RemoteAccessMethod::Lan, status);
    }

    fn has_problem(&self) -> bool {
        let status = self.0.status.lock().unwrap_or_else(PoisonError::into_inner);
        matches!(*status, RemoteAccessState::Problem { .. })
    }

    fn wanted(&self, on: bool) -> anyhow::Result<Option<(String, u16)>> {
        let parts = &self.0.parts;
        let covers_network = |(host, _): &(String, u16)| !is_loopback_host(host);
        if !on || parts.always.as_ref().is_some_and(covers_network) {
            return Ok(parts.always.clone());
        }
        let port = match parts.port {
            Some(port) => port,
            None => network(&parts.settings)?["httpsPort"]
                .whole_u64()
                .and_then(|port| u16::try_from(port).ok())
                .unwrap_or(3748),
        };
        Ok(Some((ANY.to_owned(), port)))
    }

    /// Makes or loads a certificate for the current addresses and announces them.
    async fn certify(&self, host: &str, port: u16) -> Result<TlsAcceptor, RemoteAccessProblem> {
        let parts = &self.0.parts;
        let (home, bound) = (parts.home.clone(), host.to_owned());
        let material = tokio::task::spawn_blocking(move || {
            let hosts = tls::share::certificate_hosts(&bound, &tls::share::interfaces());
            tls::lan::ensure(&home, &hosts)
        });
        let material = material.await.map_err(failed)?.map_err(failed)?;
        let config = material.server_config().map_err(failed)?;
        let https = Arc::new(MobileHttps {
            port,
            primary_host: material.primary_host().to_owned(),
            hosts: material.hosts,
            ca_cert_pem: material.ca_cert_pem,
        });
        parts.network.set_lan(Some((host.to_owned(), https)));
        Ok(TlsAcceptor::from(config))
    }

    /// Says where it listens now, in the status and in `daemon.json`.
    fn announce(&self) {
        let parts = &self.0.parts;
        let mut file = parts.daemon_file.clone();
        if let Some(https) = parts.network.lan_https() {
            let address = https.app_url(&https.primary_host);
            file.mobile_https = Some(MobileHttpsFile {
                port: f64::from(https.port),
                url: address.clone(),
                ca_cert_url: https.ca_cert_url(&https.primary_host),
            });
            self.set(if https.primary_host == "localhost" {
                RemoteAccessState::Problem {
                    problem: failed("This computer is not connected to a network."),
                }
            } else {
                RemoteAccessState::Ready { address }
            });
        }
        if let Err(error) = parts.lease.publish(file) {
            tracing::warn!(%error, "could not write daemon.json");
        }
    }

    async fn start(&self, host: String, port: u16) -> Result<Running, RemoteAccessProblem> {
        let parts = &self.0.parts;
        let socket = listener::bind(&host, port)
            .await
            .map_err(|error| match error.kind() {
                io::ErrorKind::AddrInUse => RemoteAccessProblem::PortInUse {
                    https_port: i64::from(port),
                },
                _ => failed(format!("Cannot listen on {host}:{port}: {error}")),
            })?;
        let known = addresses();
        let acceptor = Arc::new(RwLock::new(self.certify(&host, port).await?));
        self.announce();
        tracing::info!(%host, port, "listening for devices on the same network");

        let stop = parts.stop.child_token();
        let (front, ends, tls) = (parts.front.clone(), stop.clone(), acceptor.clone());
        let setup = mobile::router(parts.network.clone());
        let accepting = tokio::spawn(async move {
            listener::accept(socket, &ends, |stream, peer| {
                let acceptor = tls.read().unwrap_or_else(PoisonError::into_inner).clone();
                let conn = ConnInfo {
                    peer: Some(peer.ip()),
                    tls: true,
                    ..ConnInfo::default()
                };
                let serving = connection(
                    stream,
                    acceptor,
                    setup.clone(),
                    front.clone(),
                    conn,
                    ends.child_token(),
                );
                tokio::spawn(serving);
            })
            .await;
        });
        tokio::spawn(self.clone().follow_addresses(
            host.clone(),
            port,
            known,
            acceptor,
            stop.clone(),
        ));
        Ok(Running {
            host,
            port,
            stop,
            accepting,
        })
    }

    /// Joining another network needs a certificate for the new address. Open
    /// connections keep the old one.
    async fn follow_addresses(
        self,
        host: String,
        port: u16,
        mut known: Vec<String>,
        acceptor: Arc<RwLock<TlsAcceptor>>,
        stop: CancellationToken,
    ) {
        loop {
            tokio::select! {
                () = stop.cancelled() => return,
                () = tokio::time::sleep(REFRESH) => {}
            }
            let current = addresses();
            if current == known {
                continue;
            }
            // A stop waits here, so that it is not announced over.
            let running = self.0.running.lock().await;
            if stop.is_cancelled() {
                return;
            }
            match self.certify(&host, port).await {
                Ok(next) => {
                    *acceptor.write().unwrap_or_else(PoisonError::into_inner) = next;
                    known = current;
                    self.announce();
                }
                Err(problem) => tracing::warn!(?problem, "cannot renew the certificate"),
            }
            drop(running);
        }
    }

    async fn end(&self, running: Option<Running>) {
        let Some(running) = running else { return };
        running.stop.cancel();
        // The port is free once the listener is dropped.
        let _ = running.accepting.await;
        self.0.parts.network.set_lan(None);
        self.announce();
    }
}

fn is_loopback_host(host: &str) -> bool {
    host == "localhost" || is_loopback_address(host)
}

/// Where other devices could reach this machine.
fn addresses() -> Vec<String> {
    let mut addresses: Vec<String> = tls::share::interfaces()
        .iter()
        .filter(|interface| !tls::share::is_virtual(&interface.name))
        .map(|interface| interface.address.to_string())
        .collect();
    addresses.sort();
    addresses
}

async fn connection(
    stream: TcpStream,
    acceptor: TlsAcceptor,
    setup: Router,
    front: Arc<Front>,
    conn: ConnInfo,
    stop: CancellationToken,
) {
    let mut first = [0];
    let started = tokio::select! {
        () = stop.cancelled() => return,
        started = tokio::time::timeout(HEADER_TIMEOUT, stream.peek(&mut first)) => started,
    };
    if !matches!(started, Ok(Ok(1))) {
        return;
    }
    if first[0] != TLS_HANDSHAKE {
        let service = hyper_util::service::TowerToHyperService::new(setup);
        return listener::serve_io(stream, service, stop).await;
    }
    let accepted = tokio::select! {
        () = stop.cancelled() => return,
        accepted = tokio::time::timeout(HEADER_TIMEOUT, acceptor.accept(stream)) => accepted,
    };
    match accepted {
        Ok(Ok(stream)) => listener::connection(stream, front, conn, stop).await,
        Ok(Err(error)) => tracing::debug!(%error, "a TLS handshake failed"),
        Err(_) => {}
    }
}

#[async_trait]
impl Transport for Lan {
    fn method(&self) -> RemoteAccessMethod {
        RemoteAccessMethod::Lan
    }

    async fn apply(&self, on: bool) {
        let mut running = self.0.running.lock().await;
        if self.0.parts.stop.is_cancelled() {
            return;
        }
        let wanted = match self.wanted(on) {
            Ok(wanted) => wanted,
            Err(error) => {
                return self.set(RemoteAccessState::Problem {
                    problem: failed(error),
                });
            }
        };
        if let (Some(current), Some((host, port))) = (&*running, &wanted)
            && (&current.host, &current.port) == (host, port)
            && !self.has_problem()
        {
            // It may have been listening while another method was shown.
            return self.announce();
        }
        self.end(running.take()).await;
        let Some((host, port)) = wanted else {
            return self.set(RemoteAccessState::Off);
        };
        self.set(RemoteAccessState::Starting);
        match self.start(host, port).await {
            Ok(started) => *running = Some(started),
            Err(problem) => {
                tracing::error!(?problem, "the local network cannot be served");
                self.0.parts.network.set_lan(None);
                self.set(RemoteAccessState::Problem { problem });
            }
        }
    }

    async fn close(&self) {
        let running = self.0.running.lock().await.take();
        if let Some(running) = running {
            running.stop.cancel();
            let _ = running.accepting.await;
        }
    }
}

#[cfg(test)]
#[path = "tests/lan.rs"]
mod tests;
