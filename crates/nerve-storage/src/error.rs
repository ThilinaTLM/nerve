//! Failures that carry a wire code.

use std::io;
use std::path::PathBuf;

use crate::home::AdmissionKind;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    /// Another live process owns the home.
    #[error("{0}")]
    HomeLocked(String),
    #[error("[DAEMON_LEASE_CONFLICT] A live Nerve daemon already owns daemon.json.")]
    LeaseConflict,
    /// The home was refused. Clients read the kind from the prefix.
    #[error("[NERVE_HOME_ADMISSION:{}] {reason}", kind.as_str())]
    HomeUnsupported { kind: AdmissionKind, reason: String },
    #[error("Nerve daemon token is missing.")]
    TokenMissing,
    #[error("The local authentication token at {} is empty.", .0.display())]
    TokenEmpty(PathBuf),
    /// An upgrade failed or could not run. The report on disk says more.
    #[error("{0}")]
    Migration(String),
    /// A maintenance command refused its input.
    #[error("{0}")]
    Refused(String),
    #[error("The wait for the Nerve home was cancelled.")]
    Cancelled,
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl StorageError {
    pub fn code(&self) -> &'static str {
        match self {
            StorageError::HomeLocked(_) => "STORAGE_HOME_LOCKED",
            StorageError::LeaseConflict => "DAEMON_LEASE_CONFLICT",
            StorageError::HomeUnsupported { .. } => "HOME_UNSUPPORTED",
            StorageError::TokenMissing => "TOKEN_MISSING",
            StorageError::TokenEmpty(_) => "TOKEN_EMPTY",
            StorageError::Migration(_)
            | StorageError::Refused(_)
            | StorageError::Cancelled
            | StorageError::Io(_) => "STORAGE_FAILED",
        }
    }
}
