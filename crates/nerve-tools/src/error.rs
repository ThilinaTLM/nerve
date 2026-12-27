use serde_json::Value;

/// Why a tool did not produce a result.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ToolError {
    /// The call was cancelled before it had an effect, or stopped cleanly.
    #[error("{message}")]
    Cancelled { message: String },
    #[error("{message}")]
    Failed {
        code: Option<String>,
        message: String,
        details: Option<Value>,
        retryable: bool,
    },
}

impl ToolError {
    /// A failure with only a message, like a thrown `Error`.
    pub fn message(message: impl Into<String>) -> Self {
        Self::Failed {
            code: None,
            message: message.into(),
            details: None,
            retryable: false,
        }
    }

    pub fn coded(code: &str, message: impl Into<String>, details: Value, retryable: bool) -> Self {
        Self::Failed {
            code: Some(code.to_owned()),
            message: message.into(),
            details: Some(details),
            retryable,
        }
    }

    pub fn cancelled() -> Self {
        Self::Cancelled {
            message: "This operation was aborted".to_owned(),
        }
    }
}
