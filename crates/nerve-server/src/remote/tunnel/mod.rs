//! Private remote access through Tailscale Serve.
//!
//! [`TunnelService::apply`] brings the tunnel in line with the saved settings, one
//! call at a time. Nerve only removes the Serve entry it recognizes as its own.
//! The entry outlives the daemon only after a crash: off and shutdown remove it.

pub mod host;
pub mod tailscale;

use std::sync::{Arc, Mutex as StdMutex, PoisonError, Weak};
use std::time::Duration;

use async_trait::async_trait;
use nerve_contracts::{RemoteAccessProblem, RemoteAccessState};
use tokio::sync::Mutex;

use self::tailscale::{ServeEntry, Tailscale, funnel_exposes, node_host, serve_entry};

const DRIFT_EVERY: Duration = Duration::from_secs(60);
/// Shutdown must not hang on a stuck CLI.
const CLOSE_CLEANUP: Duration = Duration::from_secs(5);

/// The loopback listener Tailscale Serve proxies to. Closing it cuts its clients
/// off at once.
pub trait TunnelListener: Send + Sync {
    fn port(&self) -> u16;
    fn close(&self);
}

#[async_trait]
pub trait TunnelHost: Send + Sync {
    /// `None` when Tailscale is not installed.
    async fn tailscale(&self) -> Option<Arc<dyn Tailscale>>;
    /// On `port`, or on any free loopback port when that is absent or taken.
    async fn open_listener(&self, port: Option<u16>) -> std::io::Result<Box<dyn TunnelListener>>;
    /// So that a later run recognizes its own leftover Serve entry.
    async fn save_listener_port(&self, port: u16) -> Result<(), String>;
    /// Waits for the first HTTPS response, which proves the certificate.
    async fn warm_up(&self, url: &str) -> bool;
    /// The origin requests of the tunnel are resolved against.
    fn set_origin(&self, origin: Option<String>);
    fn publish(&self, status: &RemoteAccessState);
}

/// What the saved settings ask for.
#[derive(Debug, Clone, Copy)]
pub struct Wanted {
    pub enabled: bool,
    pub https_port: u64,
    pub listener_port: Option<u16>,
}

#[derive(Clone)]
struct Served {
    cli: Arc<dyn Tailscale>,
    host: String,
    https_port: u64,
    target: String,
}

struct Active {
    listener: Box<dyn TunnelListener>,
    served: Served,
    /// Tells a replaced tunnel from the current one.
    id: u64,
}

struct State {
    active: Option<Active>,
    /// Our entry that could not be removed; the next stop or close retries.
    leftover: Option<Served>,
    enabled: bool,
    https_port: u64,
    next_id: u64,
}

struct Inner {
    host: Arc<dyn TunnelHost>,
    status: StdMutex<RemoteAccessState>,
    state: Mutex<State>,
    drift_every: Duration,
}

#[derive(Clone)]
pub struct TunnelService(Arc<Inner>);

fn failed(detail: impl ToString) -> RemoteAccessProblem {
    RemoteAccessProblem::CommandFailed {
        detail: detail.to_string(),
    }
}

impl Inner {
    fn set(&self, status: RemoteAccessState) {
        let mut held = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        *held = status.clone();
        drop(held);
        self.host.publish(&status);
    }

    fn fail(&self, problem: RemoteAccessProblem) {
        tracing::warn!(?problem, "the private tunnel is unavailable");
        self.set(RemoteAccessState::Problem { problem });
    }

    fn status(&self) -> RemoteAccessState {
        let held = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        held.clone()
    }

    /// Nothing resolves against the tunnel origin any more.
    fn detach(&self, state: &mut State) -> Option<Served> {
        self.host.set_origin(None);
        let active = state.active.take()?;
        // Cut tunnel clients off first; the CLI can take seconds.
        active.listener.close();
        Some(active.served)
    }

    /// Removes the Serve entry when it is ours.
    async fn remove_entry(served: &Served) -> Result<(), RemoteAccessProblem> {
        let status = served.cli.serve_status().await.map_err(failed)?;
        let entry = serve_entry(
            &status,
            &served.host,
            served.https_port,
            &served.target,
            None,
        );
        match entry {
            ServeEntry::Ours { .. } => served.cli.serve_off(served.https_port).await,
            _ => Ok(()),
        }
    }

    /// `false` when our entry could not be removed; the problem is published.
    async fn stop(&self, state: &mut State) -> bool {
        let entry = self.detach(state).or_else(|| state.leftover.take());
        state.leftover = None;
        if let Some(entry) = entry
            && let Err(problem) = Self::remove_entry(&entry).await
        {
            state.leftover = Some(entry);
            self.fail(problem);
            return false;
        }
        if self.status() != RemoteAccessState::Off {
            self.set(RemoteAccessState::Off);
        }
        true
    }

    async fn begin(
        &self,
        wanted: Wanted,
    ) -> Result<(Box<dyn TunnelListener>, Served), RemoteAccessProblem> {
        let cli = self.host.tailscale().await;
        let cli = cli.ok_or(RemoteAccessProblem::NotInstalled)?;
        let node = cli.status().await.map_err(|message| {
            // `tailscale status` fails outright when tailscaled is not running.
            let lower = message.to_lowercase();
            if lower.contains("tailscaled") || lower.contains("connect") {
                RemoteAccessProblem::NotRunning
            } else {
                failed(message)
            }
        })?;
        let host = node_host(&node)?;
        let listener = self.host.open_listener(wanted.listener_port).await;
        let listener = listener.map_err(failed)?;
        let served = Served {
            cli,
            host,
            https_port: wanted.https_port,
            target: format!("http://127.0.0.1:{}", listener.port()),
        };
        match self.publish_entry(wanted, listener.port(), &served).await {
            Ok(()) => Ok((listener, served)),
            Err(problem) => {
                listener.close();
                Err(problem)
            }
        }
    }

    /// Makes `tailscale serve` proxy to our listener, privately.
    async fn publish_entry(
        &self,
        wanted: Wanted,
        port: u16,
        served: &Served,
    ) -> Result<(), RemoteAccessProblem> {
        if Some(port) != wanted.listener_port {
            self.host.save_listener_port(port).await.map_err(failed)?;
        }
        let status = served.cli.serve_status().await.map_err(failed)?;
        let previous = wanted
            .listener_port
            .filter(|saved| *saved != port)
            .map(|saved| format!("http://127.0.0.1:{saved}"));
        let https_port = served.https_port;
        let entry = serve_entry(
            &status,
            &served.host,
            https_port,
            &served.target,
            previous.as_deref(),
        );
        if entry == ServeEntry::Other {
            return Err(RemoteAccessProblem::PortInUse {
                https_port: https_port as i64,
            });
        }
        if funnel_exposes(&status, &served.target) {
            if matches!(entry, ServeEntry::Ours { .. }) {
                // The problem to report is the exposure.
                let _ = Self::remove_entry(served).await;
            }
            return Err(RemoteAccessProblem::FunnelEnabled {
                https_port: https_port as i64,
            });
        }
        if entry == ServeEntry::Stale {
            served.cli.serve_off(https_port).await?;
        }
        if matches!(entry, ServeEntry::Absent | ServeEntry::Stale) {
            served.cli.serve(https_port, &served.target).await?;
        }
        Ok(())
    }

    /// While active, the Serve entry must still be ours and private.
    async fn check_drift(&self, id: u64) -> bool {
        let mut state = self.state.lock().await;
        let Some(served) = state
            .active
            .as_ref()
            .filter(|active| active.id == id)
            .map(|active| active.served.clone())
        else {
            return false;
        };
        // A busy or restarting tailscaled is not a change of the entry.
        let status = match served.cli.serve_status().await {
            Ok(status) => status,
            Err(error) => {
                tracing::warn!(%error, "cannot check the Serve entry");
                return true;
            }
        };
        let entry = serve_entry(
            &status,
            &served.host,
            served.https_port,
            &served.target,
            None,
        );
        let funnel = funnel_exposes(&status, &served.target);
        let ours = matches!(entry, ServeEntry::Ours { .. });
        if !funnel && ours {
            return true;
        }
        self.detach(&mut state);
        if ours && let Err(problem) = Self::remove_entry(&served).await {
            tracing::warn!(?problem, "cannot remove the Serve entry");
        }
        self.fail(if funnel {
            RemoteAccessProblem::FunnelEnabled {
                https_port: served.https_port as i64,
            }
        } else {
            RemoteAccessProblem::EntryChanged
        });
        false
    }
}

fn watch(inner: Weak<Inner>, id: u64, every: Duration) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(every).await;
            let Some(inner) = inner.upgrade() else { return };
            if !inner.check_drift(id).await {
                return;
            }
        }
    });
}

impl TunnelService {
    pub fn new(host: Arc<dyn TunnelHost>) -> Self {
        Self::checking_every(host, DRIFT_EVERY)
    }

    pub fn checking_every(host: Arc<dyn TunnelHost>, drift_every: Duration) -> Self {
        TunnelService(Arc::new(Inner {
            host,
            status: StdMutex::new(RemoteAccessState::Off),
            state: Mutex::new(State {
                active: None,
                leftover: None,
                enabled: false,
                https_port: 443,
                next_id: 0,
            }),
            drift_every,
        }))
    }

    pub fn status(&self) -> RemoteAccessState {
        self.0.status()
    }

    /// Enables, disables or moves the tunnel. The same settings again retry after
    /// a problem, for example once the user approved Serve.
    pub async fn apply(&self, wanted: Wanted) {
        let inner = &self.0;
        let mut state = inner.state.lock().await;
        let changed = wanted.enabled != state.enabled || wanted.https_port != state.https_port;
        state.enabled = wanted.enabled;
        state.https_port = wanted.https_port;
        if !changed && !matches!(inner.status(), RemoteAccessState::Problem { .. }) {
            return;
        }
        if !inner.stop(&mut state).await || !wanted.enabled {
            return;
        }
        inner.set(RemoteAccessState::Starting);
        let (listener, served) = match inner.begin(wanted).await {
            Ok(started) => started,
            Err(problem) => return inner.fail(problem),
        };
        let url = match served.https_port {
            443 => format!("https://{}", served.host),
            port => format!("https://{}:{port}", served.host),
        };
        state.next_id += 1;
        let id = state.next_id;
        state.active = Some(Active {
            listener,
            served,
            id,
        });
        inner.host.set_origin(Some(url.clone()));
        inner.set(RemoteAccessState::Certificate {
            address: url.clone(),
        });
        watch(Arc::downgrade(inner), id, inner.drift_every);
        // Outside the lock: issuing takes tens of seconds and must not delay off.
        let inner = inner.clone();
        tokio::spawn(async move {
            let ready = inner.host.warm_up(&url).await;
            let state = inner.state.lock().await;
            if state.active.as_ref().is_none_or(|active| active.id != id) {
                return;
            }
            // After a timeout the tunnel stays up: a late certificate still works.
            if ready {
                inner.set(RemoteAccessState::Ready { address: url });
            } else {
                inner.fail(failed("Tailscale could not get a certificate"));
            }
        });
    }

    /// Daemon shutdown: the listener first, then our Serve entry, so that Serve
    /// never routes to a port someone else may take over.
    pub async fn close(&self) {
        let inner = &self.0;
        let mut state = inner.state.lock().await;
        let entry = inner.detach(&mut state).or_else(|| state.leftover.take());
        let Some(entry) = entry else { return };
        let removed = tokio::time::timeout(CLOSE_CLEANUP, Inner::remove_entry(&entry)).await;
        let problem = match removed {
            Ok(Ok(())) => return,
            Ok(Err(problem)) => problem,
            Err(_) => failed("tailscale did not respond"),
        };
        state.leftover = Some(entry);
        inner.fail(problem);
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
