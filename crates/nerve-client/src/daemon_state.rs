//! What the daemon an app started is doing. Portable: views show it, and in a
//! browser there is never one.

use std::path::PathBuf;

/// Restarts in a row before giving up.
pub const MAX_RESTART_ATTEMPTS: u32 = 5;

/// What the supervised daemon is doing.
#[derive(Clone, Debug, PartialEq)]
pub enum DaemonState {
    /// Started; not answering yet.
    Starting,
    /// Answering `/api/health` (storage may still be upgrading).
    Running,
    /// It exited or a restart was requested; the next start is waiting
    /// out its backoff.
    Restarting { attempt: u32, reason: String },
    /// Restarting gave up. `Supervisor::restart` tries again.
    Failed {
        reason: String,
        crash_report: Option<PathBuf>,
    },
    /// Another process owns the home; this app no longer manages a daemon.
    Adopted,
}

/// A browser never starts a daemon, so this has no values.
#[cfg(target_family = "wasm")]
pub enum Supervisor {}

#[cfg(target_family = "wasm")]
impl Supervisor {
    pub fn restart(&self) {
        match *self {}
    }
}
