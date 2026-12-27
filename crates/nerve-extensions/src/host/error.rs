//! `ExtensionError` of the extension API: what crosses between the host and extension code.

use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    BadRequest,
    NotFound,
    Conflict,
    Forbidden,
    Denied,
    RateLimited,
    Unauthorized,
    ServerError,
}

impl ErrorCode {
    const ALL: [Self; 8] = [
        Self::BadRequest,
        Self::NotFound,
        Self::Conflict,
        Self::Forbidden,
        Self::Denied,
        Self::RateLimited,
        Self::Unauthorized,
        Self::ServerError,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::BadRequest => "BAD_REQUEST",
            Self::NotFound => "NOT_FOUND",
            Self::Conflict => "CONFLICT",
            Self::Forbidden => "FORBIDDEN",
            Self::Denied => "DENIED",
            Self::RateLimited => "RATE_LIMITED",
            Self::Unauthorized => "UNAUTHORIZED",
            Self::ServerError => "SERVER_ERROR",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|known| known.as_str() == code)
    }
}

/// A failure of a host service or of extension code.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct ExtensionError {
    /// `None`: a plain error, thrown as `Error`.
    pub code: Option<ErrorCode>,
    pub message: String,
    pub fix: Option<String>,
}

impl ExtensionError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code: Some(code),
            message: message.into(),
            fix: None,
        }
    }

    pub fn bad(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::BadRequest, message)
    }

    pub fn denied(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Denied, message)
    }

    pub fn plain(message: impl Into<String>) -> Self {
        Self {
            code: None,
            message: message.into(),
            fix: None,
        }
    }

    /// `{ name, message, code?, fix? }` as the runtime libraries read it.
    pub fn to_wire(&self) -> Value {
        let mut wire = Map::new();
        let name = match self.code {
            Some(_) => "ExtensionError",
            None => "Error",
        };
        wire.insert("name".into(), name.into());
        wire.insert("message".into(), self.message.clone().into());
        if let Some(code) = self.code {
            wire.insert("code".into(), code.as_str().into());
        }
        if let Some(fix) = &self.fix {
            wire.insert("fix".into(), fix.clone().into());
        }
        Value::Object(wire)
    }

    /// The error of a runtime library's reply; `fallback` when it has no message.
    pub fn from_wire(wire: &Value, fallback: &str) -> Self {
        Self {
            code: wire["code"].as_str().and_then(ErrorCode::parse),
            message: wire["message"].as_str().unwrap_or(fallback).to_owned(),
            fix: wire["fix"].as_str().map(str::to_owned),
        }
    }
}

impl From<nerve_pi::accounts::extension::ServiceError> for ExtensionError {
    fn from(error: nerve_pi::accounts::extension::ServiceError) -> Self {
        Self {
            code: ErrorCode::parse(error.code),
            message: error.message,
            fix: None,
        }
    }
}
