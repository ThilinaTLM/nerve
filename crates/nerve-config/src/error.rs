//! The errors of this crate. The message is what a client or the model reads.

use crate::schema::Issues;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("Scoped configuration changed; reload before saving")]
    Conflict,
    #[error("Scoped configuration is unavailable; authoritative reload required")]
    Unavailable,
    #[error(transparent)]
    Invalid(#[from] Issues),
    /// A refusal with a status and code for the wire, such as `PROJECT_CONFIGURATION_BUSY`.
    #[error("{message}")]
    Coded {
        status: u16,
        code: &'static str,
        message: String,
        retryable: bool,
    },
    /// Everything else; only the message matters.
    #[error("{0}")]
    Message(String),
}

impl ConfigError {
    pub fn msg(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }
}

impl From<std::io::Error> for ConfigError {
    fn from(error: std::io::Error) -> Self {
        Self::Message(error.to_string())
    }
}

impl From<nerve_storage::db::DbError> for ConfigError {
    fn from(error: nerve_storage::db::DbError) -> Self {
        Self::Message(error.to_string())
    }
}

impl From<rusqlite::Error> for ConfigError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Message(error.to_string())
    }
}

impl From<crate::ports::PortError> for ConfigError {
    fn from(error: crate::ports::PortError) -> Self {
        Self::Message(error.0)
    }
}

pub type Result<T> = std::result::Result<T, ConfigError>;
