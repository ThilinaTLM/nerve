//! The one error every operation handler returns. The server maps it to the
//! protocol and HTTP envelopes.

use serde_json::{Map, Value};

use crate::{ErrorData, ErrorDataRecovery, NerveErrorCode};

/// What failed. The two WebSocket channels report these differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiErrorKind {
    /// A refusal by a service, with its own status and code (`ApplicationError`).
    Domain,
    /// A value failed schema validation inside a handler (a `ZodError`).
    Validation,
    /// A conversation asset does not exist (`MissingAssetError`).
    MissingAsset,
    /// Anything else (a thrown `Error`).
    Unexpected,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ApiError {
    pub kind: ApiErrorKind,
    /// HTTP status of a domain refusal.
    pub status: u16,
    /// The service's own code, such as `PROJECT_CONFIGURATION_BUSY`.
    pub code: String,
    pub message: String,
    /// `None` derives it from the status: 429 and 5xx are retryable.
    pub retryable: Option<bool>,
    pub details: Option<Box<Map<String, Value>>>,
    pub recovery: Option<Box<ErrorDataRecovery>>,
}

impl ApiError {
    /// A refusal by a service.
    pub fn new(status: u16, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind: ApiErrorKind::Domain,
            status,
            code: code.into(),
            message: message.into(),
            retryable: None,
            details: None,
            recovery: None,
        }
    }

    /// Any failure that is not a refusal: `INTERNAL_ERROR`.
    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            kind: ApiErrorKind::Unexpected,
            ..Self::new(500, "INTERNAL_ERROR", message)
        }
    }

    /// A schema validation failure inside a handler. `message` is the text of
    /// the `ZodError`, `details` its flattened form.
    pub fn validation(message: impl Into<String>, details: Map<String, Value>) -> Self {
        Self {
            kind: ApiErrorKind::Validation,
            details: Some(Box::new(details)),
            ..Self::new(422, "VALIDATION_FAILED", message)
        }
    }

    pub fn missing_asset(message: impl Into<String>) -> Self {
        Self {
            kind: ApiErrorKind::MissingAsset,
            ..Self::new(404, "RESOURCE_NOT_FOUND", message)
        }
    }

    pub fn retryable(mut self, retryable: bool) -> Self {
        self.retryable = Some(retryable);
        self
    }

    pub fn details(mut self, details: Map<String, Value>) -> Self {
        self.details = Some(Box::new(details));
        self
    }

    pub fn recovery(mut self, recovery: ErrorDataRecovery) -> Self {
        self.recovery = Some(Box::new(recovery));
        self
    }

    /// The wire form on the workbench channel and over HTTP. Details are not
    /// redacted here.
    pub fn to_wire(&self) -> ErrorData {
        let (code, message, retryable, details) = match self.kind {
            ApiErrorKind::Validation => (
                NerveErrorCode::ValidationFailed,
                "Protocol response validation failed".to_string(),
                false,
                self.details.as_deref(),
            ),
            ApiErrorKind::Unexpected => (
                NerveErrorCode::InternalError,
                self.message.clone(),
                true,
                self.details.as_deref(),
            ),
            ApiErrorKind::Domain | ApiErrorKind::MissingAsset => (
                wire_code(self.status, &self.code),
                self.message.clone(),
                self.retryable
                    .unwrap_or(self.status == 429 || self.status >= 500),
                self.details.as_deref(),
            ),
        };
        ErrorData {
            code,
            message,
            retryable,
            close: None,
            details: details.cloned(),
            recovery: self.recovery.as_deref().cloned(),
        }
    }
}

/// The wire code of a domain refusal (`protocolCodeForHttpError`).
pub fn wire_code(status: u16, code: &str) -> NerveErrorCode {
    use NerveErrorCode as C;
    match status {
        401 => C::AuthRequired,
        403 if code.contains("POLICY") => C::PolicyDenied,
        403 => C::AuthForbidden,
        404 => C::ResourceNotFound,
        409 => C::Conflict,
        422 => C::DomainValidationFailed,
        429 => C::RateLimited,
        503 => C::ServiceUnavailable,
        504 => C::OperationTimeout,
        _ if code.ends_with("_NOT_FOUND") => C::ResourceNotFound,
        _ if code.contains("POLICY") => C::PolicyDenied,
        _ if code.contains("CONFLICT") => C::Conflict,
        _ => C::InternalError,
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ApiError {}
