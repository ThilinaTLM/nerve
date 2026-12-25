//! Host failures as a script sees them.

/// What a script sees as `HostError.code`; every host failure has one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostErrorCode {
    BadRequest,
    NotFound,
    Conflict,
    Forbidden,
    Denied,
    RateLimited,
    Unauthorized,
    ServerError,
}

impl HostErrorCode {
    pub const ALL: [Self; 8] = [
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
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct SdkError {
    pub code: HostErrorCode,
    pub message: String,
    /// A wrong argument rather than a host refusal: the method's declaration is
    /// appended the first time, so the call can be fixed without `sdk.describe`.
    pub teach: bool,
}

impl SdkError {
    pub fn new(code: HostErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            teach: false,
        }
    }

    /// A wrong argument.
    pub fn argument(message: impl Into<String>) -> Self {
        Self {
            code: HostErrorCode::BadRequest,
            message: message.into(),
            teach: true,
        }
    }

    pub fn denied(message: impl Into<String>) -> Self {
        Self::new(HostErrorCode::Denied, message)
    }
}
