//! The daemon connection: the conversation channel's state, the lifecycle
//! while it is down, the daemon this app started, and the daemon's status.

use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{AppContext as _, Context, Task};
use nerve_client::contracts::{ServerLifecycle, StatusResponse};
use nerve_client::{DaemonState, DaemonTarget, Supervisor};

use crate::backend::{Health, Inputs};
use crate::model::assign;

/// The lifecycle poll's interval while disconnected.
const LIFECYCLE_POLL: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, PartialEq)]
pub enum Connection {
    Connecting,
    Connected,
    Disconnected(String),
    /// A remote daemon refused this device; nothing retries.
    SignedOut(String),
}

/// How the user goes on after a failed startup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecoveryAction {
    /// Try again, first setting aside these failed items.
    Retry { discard: Vec<String> },
    /// Restore the data from before the upgrade.
    Rollback,
}

/// The last [`RecoveryAction`]'s request. What it leads to shows in the
/// lifecycle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Recovery {
    #[default]
    Idle,
    Requested,
    Refused(String),
}

/// The supervisor of the daemon this app started, and its state changes.
pub type OwnedDaemon = (Supervisor, UnboundedReceiver<DaemonState>);

pub struct ConnectionState {
    target: DaemonTarget,
    connection: Connection,
    /// Whether this session has connected once: before, the window shows a
    /// startup screen; after, an overlay over the stale workspace.
    ever_connected: bool,
    /// The server lifecycle, polled while disconnected (startup and upgrade
    /// progress, a failed startup).
    lifecycle: Option<ServerLifecycle>,
    recovery: Recovery,
    /// The daemon this app started, and what it is doing; `None` when
    /// another process owns the daemon.
    supervisor: Option<(Supervisor, DaemonState)>,
    /// The daemon's status (id, data directory, version), read on connect.
    status: Option<StatusResponse>,
    _lifecycle_poll: Task<()>,
    _daemon: Option<Task<()>>,
}

impl ConnectionState {
    pub fn new(target: DaemonTarget, daemon: Option<OwnedDaemon>, cx: &mut Context<Self>) -> Self {
        let (supervisor, daemon_states) = daemon.unzip();
        let this = Self {
            connection: Connection::Connecting,
            ever_connected: false,
            lifecycle: None,
            recovery: Recovery::Idle,
            supervisor: supervisor.map(|s| (s, DaemonState::Starting)),
            status: None,
            _lifecycle_poll: Self::poll_lifecycle(target.clone(), cx),
            _daemon: daemon_states.map(|mut states| {
                cx.spawn(async move |this, cx| {
                    while let Some(state) = states.next().await {
                        if this.update(cx, |s, cx| s.daemon_state(state, cx)).is_err() {
                            break;
                        }
                    }
                })
            }),
            target,
        };
        this.load_status(cx);
        this
    }

    pub fn is_connected(&self) -> bool {
        self.connection == Connection::Connected
    }

    pub fn ever_connected(&self) -> bool {
        self.ever_connected
    }

    pub fn status(&self) -> Option<&StatusResponse> {
        self.status.as_ref()
    }

    /// What the window shows about the daemon.
    pub fn health(&self) -> Health {
        Health::of(Inputs {
            owned: self.supervisor.as_ref().map(|(_, state)| state),
            connection: &self.connection,
            lifecycle: self.lifecycle.as_ref(),
            ever_connected: self.ever_connected,
        })
    }

    /// Whether this app started the daemon (and can restart it).
    pub fn owns_daemon(&self) -> bool {
        self.supervisor.is_some()
    }

    /// The state of the daemon this app started.
    pub fn owned_daemon(&self) -> Option<&DaemonState> {
        self.supervisor.as_ref().map(|(_, state)| state)
    }

    /// Restarts the daemon this app started.
    pub fn restart_daemon(&self) {
        if let Some((supervisor, _)) = &self.supervisor {
            supervisor.restart();
        }
    }

    pub fn recovery(&self) -> &Recovery {
        &self.recovery
    }

    /// Tells a daemon whose startup failed how to go on.
    pub fn recover(&mut self, action: RecoveryAction, cx: &mut Context<Self>) {
        if self.recovery == Recovery::Requested {
            return;
        }
        self.recovery = Recovery::Requested;
        cx.notify();
        let target = self.target.clone();
        cx.spawn(async move |this, cx| {
            let request = action.clone();
            let result = cx
                .background_spawn(async move {
                    match request {
                        RecoveryAction::Retry { discard } => {
                            nerve_client::retry_lifecycle(&target, &discard).await
                        }
                        RecoveryAction::Rollback => nerve_client::rollback_lifecycle(&target).await,
                    }
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                match result {
                    Ok(lifecycle) => {
                        s.recovery = Recovery::Idle;
                        if !s.is_connected() {
                            s.lifecycle = Some(lifecycle);
                        }
                    }
                    Err(e) => {
                        let what = match action {
                            RecoveryAction::Retry { .. } => "Nerve could not try again",
                            RecoveryAction::Rollback => "Nerve could not restore your data",
                        };
                        s.recovery = Recovery::Refused(format!("{what}: {e:#}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_connection(&mut self, connection: Connection, cx: &mut Context<Self>) {
        let connected = connection == Connection::Connected;
        let mut changed = assign(&mut self.connection, connection);
        if connected {
            changed |= assign(&mut self.ever_connected, true);
            changed |= assign(&mut self.lifecycle, None);
            // Another daemon may have answered.
            self.load_status(cx);
        }
        if changed {
            cx.notify();
        }
    }

    /// Reads the daemon's status over HTTP; the status bar and the session
    /// details in the context popover share it.
    fn load_status(&self, cx: &mut Context<Self>) {
        let target = self.target.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { nerve_client::get_status(&target).await })
                .await;
            let _ = this.update(cx, |s, cx| match result {
                Ok(status) => {
                    s.status = Some(status);
                    cx.notify();
                }
                Err(e) => tracing::warn!("client-config: {e:#}"),
            });
        })
        .detach();
    }

    fn daemon_state(&mut self, state: DaemonState, cx: &mut Context<Self>) {
        tracing::debug!("daemon: {state:?}");
        if state == DaemonState::Adopted {
            // Another process owns the home now; just connect to it.
            self.supervisor = None;
        } else if let Some((_, current)) = &mut self.supervisor {
            *current = state;
        }
        cx.notify();
    }

    /// Reads `/api/lifecycle` while the conversation channel is down, so the
    /// window can show startup and upgrade progress or a failed startup.
    fn poll_lifecycle(target: DaemonTarget, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LIFECYCLE_POLL).await;
                let Ok(connected) = this.read_with(cx, |s, _| s.is_connected()) else {
                    break;
                };
                // A refused credential is not asked about again.
                let signed_out = this
                    .read_with(cx, |s, _| matches!(s.connection, Connection::SignedOut(_)))
                    .unwrap_or_default();
                if connected || signed_out {
                    continue;
                }
                let target = target.clone();
                let lifecycle = cx
                    .background_spawn(
                        async move { nerve_client::get_lifecycle(&target).await.ok() },
                    )
                    .await;
                let updated = this.update(cx, |s, cx| {
                    // A late answer must not outlive the connection.
                    if !s.is_connected() && assign(&mut s.lifecycle, lifecycle) {
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
    }
}
