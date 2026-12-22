//! What the window says about the Nerve daemon: one [`Health`] derived from
//! the supervisor (when this app started the daemon), the conversation
//! channel and the server lifecycle (polled while disconnected).

use std::path::PathBuf;

use nerve_client::{DaemonState, Lifecycle, LifecycleState, MAX_RESTART_ATTEMPTS};
use nerve_ui::Tone;

use crate::connection::Connection;

#[derive(Clone, Debug, PartialEq)]
pub enum Health {
    Ready,
    /// Not connected yet this session.
    Starting {
        detail: String,
    },
    /// Storage is being upgraded; `progress` is 0–1 when known.
    Upgrading {
        detail: String,
        progress: Option<f32>,
    },
    /// Was connected; the daemon is not reachable now.
    Reconnecting {
        detail: String,
    },
    /// The daemon this app started exited and is being started again.
    Restarting {
        attempt: u32,
        reason: String,
    },
    Failed {
        reason: String,
        report: Option<PathBuf>,
        retry: Option<Retry>,
    },
}

/// What "Retry" does for a [`Health::Failed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retry {
    /// Start the daemon again (the supervisor gave up).
    RestartDaemon,
    /// `POST /api/lifecycle/retry` (a retryable startup failure).
    RetryStartup,
}

/// The inputs of [`Health`].
pub struct Inputs<'a> {
    /// `None` when another process owns the daemon.
    pub owned: Option<&'a DaemonState>,
    pub connection: &'a Connection,
    pub lifecycle: Option<&'a Lifecycle>,
    pub ever_connected: bool,
}

impl Health {
    pub fn of(inputs: Inputs) -> Self {
        let Inputs {
            owned,
            connection,
            lifecycle,
            ever_connected,
        } = inputs;
        match owned {
            Some(DaemonState::Failed {
                reason,
                crash_report,
            }) => {
                return Health::Failed {
                    reason: reason.clone(),
                    report: crash_report.clone(),
                    retry: Some(Retry::RestartDaemon),
                };
            }
            Some(DaemonState::Restarting { attempt, reason }) => {
                return Health::Restarting {
                    attempt: *attempt,
                    reason: reason.clone(),
                };
            }
            _ => {}
        }
        if *connection == Connection::Connected {
            return Health::Ready;
        }
        if let Some(lifecycle) = lifecycle {
            match lifecycle.state {
                LifecycleState::Failed => {
                    let failure = lifecycle.failure.as_ref();
                    return Health::Failed {
                        reason: failure
                            .map(|f| f.message.clone())
                            .unwrap_or_else(|| lifecycle.message.clone()),
                        report: failure
                            .and_then(|f| f.report_path.clone())
                            .map(PathBuf::from),
                        retry: failure
                            .is_some_and(|f| f.retryable)
                            .then_some(Retry::RetryStartup),
                    };
                }
                LifecycleState::Upgrading => {
                    let progress = lifecycle.progress.as_ref();
                    return Health::Upgrading {
                        detail: progress
                            .map(|p| p.label.clone())
                            .unwrap_or_else(|| lifecycle.message.clone()),
                        progress: progress.and_then(|p| match (p.done, p.total) {
                            (Some(done), Some(total)) if total > 0. => {
                                Some((done / total).clamp(0., 1.) as f32)
                            }
                            _ => None,
                        }),
                    };
                }
                LifecycleState::Starting | LifecycleState::Ready => {}
            }
        }
        let starting = lifecycle
            .filter(|l| l.state == LifecycleState::Starting)
            .map(|l| l.message.clone());
        if !ever_connected {
            let detail = starting.unwrap_or_else(|| match owned {
                Some(_) => "Starting the Nerve daemon".into(),
                None => "Waiting for the Nerve daemon".into(),
            });
            return Health::Starting { detail };
        }
        let detail = starting.unwrap_or_else(|| match (owned, connection) {
            (Some(DaemonState::Starting), _) => "Starting the Nerve daemon".into(),
            (_, Connection::Disconnected(reason)) => reason.clone(),
            _ => "Waiting for the Nerve daemon".into(),
        });
        Health::Reconnecting { detail }
    }

    pub fn is_ready(&self) -> bool {
        *self == Health::Ready
    }

    /// The status bar's word.
    pub fn summary(&self) -> &'static str {
        match self {
            Health::Ready => "Connected",
            Health::Starting { .. } => "Starting",
            Health::Upgrading { .. } => "Upgrading",
            Health::Reconnecting { .. } => "Reconnecting",
            Health::Restarting { .. } => "Restarting",
            Health::Failed { .. } => "Stopped",
        }
    }

    pub fn tone(&self) -> Tone {
        match self {
            Health::Ready => Tone::Success,
            Health::Starting { .. } | Health::Upgrading { .. } => Tone::Info,
            Health::Reconnecting { .. } | Health::Restarting { .. } => Tone::Warning,
            Health::Failed { .. } => Tone::Destructive,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Health::Ready => "Connected to Nerve",
            Health::Starting { .. } => "Starting Nerve",
            Health::Upgrading { .. } => "Upgrading Nerve",
            Health::Reconnecting { .. } => "Reconnecting to Nerve",
            Health::Restarting { .. } => "Restarting Nerve",
            Health::Failed { .. } => "Nerve stopped",
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Health::Ready => String::new(),
            Health::Starting { detail }
            | Health::Upgrading { detail, .. }
            | Health::Reconnecting { detail } => detail.clone(),
            Health::Restarting { attempt, reason } => {
                format!("{reason} Attempt {attempt} of {MAX_RESTART_ATTEMPTS}.")
            }
            Health::Failed { reason, .. } => reason.clone(),
        }
    }
}

#[cfg(test)]
#[path = "tests/backend.rs"]
mod tests;
