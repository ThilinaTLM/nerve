//! What the window says about the Nerve daemon: one [`Health`] derived from
//! the supervisor (when this app started the daemon), the conversation
//! channel and the server lifecycle (polled while disconnected).

use std::path::PathBuf;

use nerve_client::contracts::{ServerLifecycle, ServerLifecycleState};
use nerve_client::{DaemonState, MAX_RESTART_ATTEMPTS, accepts_version};
use nerve_ui::Tone;

use crate::connection::Connection;
use crate::startup_failure::FailureKind;
use crate::views::transcript::thousands;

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
    /// The daemon this app started does not run and is not started again
    /// until the user asks.
    Failed {
        reason: String,
        report: Option<PathBuf>,
    },
    /// The daemon runs but could not open its storage. It waits for the user
    /// to choose how to go on.
    StartupFailed(Box<ServerLifecycle>),
    /// A remote daemon no longer accepts this device.
    SignedOut {
        reason: String,
    },
    /// The daemon is another version of Nerve, which this client cannot use.
    WrongVersion {
        server: String,
    },
}

/// The inputs of [`Health`].
pub struct Inputs<'a> {
    /// `None` when another process owns the daemon.
    pub owned: Option<&'a DaemonState>,
    pub connection: &'a Connection,
    pub lifecycle: Option<&'a ServerLifecycle>,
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
        if let Connection::SignedOut(reason) = connection {
            return Health::SignedOut {
                reason: reason.clone(),
            };
        }
        match owned {
            Some(DaemonState::Failed {
                reason,
                crash_report,
            }) => {
                return Health::Failed {
                    reason: reason.clone(),
                    report: crash_report.clone(),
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
            if !accepts_version(&lifecycle.version) {
                return Health::WrongVersion {
                    server: lifecycle.version.clone(),
                };
            }
            match lifecycle.state {
                ServerLifecycleState::Failed => {
                    return Health::StartupFailed(Box::new(lifecycle.clone()));
                }
                ServerLifecycleState::Upgrading => {
                    let progress = lifecycle.progress.as_ref();
                    return Health::Upgrading {
                        detail: match progress {
                            Some(p) => match (p.done, p.total) {
                                (Some(done), Some(total)) if total > 0. => format!(
                                    "{} · {} of {}",
                                    p.label,
                                    thousands(done as usize),
                                    thousands(total as usize)
                                ),
                                _ => p.label.clone(),
                            },
                            None => lifecycle.message.clone(),
                        },
                        progress: progress.and_then(|p| match (p.done, p.total) {
                            (Some(done), Some(total)) if total > 0. => {
                                Some((done / total).clamp(0., 1.) as f32)
                            }
                            _ => None,
                        }),
                    };
                }
                ServerLifecycleState::Starting | ServerLifecycleState::Ready => {}
            }
        }
        let starting = lifecycle
            .filter(|l| l.state == ServerLifecycleState::Starting)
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
            Health::StartupFailed(_) => "Needs attention",
            Health::WrongVersion { .. } => "Wrong version",
            Health::SignedOut { .. } => "Signed out",
        }
    }

    pub fn tone(&self) -> Tone {
        match self {
            Health::Ready => Tone::Success,
            Health::Starting { .. } | Health::Upgrading { .. } => Tone::Info,
            Health::Reconnecting { .. } | Health::Restarting { .. } => Tone::Warning,
            Health::Failed { .. }
            | Health::StartupFailed(_)
            | Health::WrongVersion { .. }
            | Health::SignedOut { .. } => Tone::Destructive,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Health::Ready => "Connected to Nerve",
            Health::Starting { .. } => "Starting Nerve",
            Health::Upgrading { .. } => "Upgrading Nerve",
            Health::Reconnecting { .. } => "Reconnecting to Nerve",
            Health::Restarting { .. } => "Restarting Nerve",
            Health::Failed { reason, .. } => {
                FailureKind::of_refusal(reason).map_or("Nerve stopped", FailureKind::title)
            }
            Health::StartupFailed(lifecycle) => FailureKind::of(lifecycle).title(),
            Health::WrongVersion { .. } => "Different versions of Nerve",
            Health::SignedOut { .. } => "This device was signed out",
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
            Health::Failed { reason, .. } => match FailureKind::of_refusal(reason) {
                Some(kind) => format!(
                    "{}\n{}",
                    kind.refusal_summary(),
                    kind.next_step(true).unwrap_or_default()
                ),
                None => reason.clone(),
            },
            Health::StartupFailed(lifecycle) => FailureKind::of(lifecycle).summary(lifecycle),
            Health::WrongVersion { server } => crate::startup_failure::wrong_version(server),
            Health::SignedOut { reason } => reason.clone(),
        }
    }
}

#[cfg(test)]
#[path = "tests/backend.rs"]
mod tests;
