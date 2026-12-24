//! The tools that run inside the server.

mod atomic;
pub mod edit;
mod files;
pub mod path;
mod queue;
pub mod read;
pub mod write;

use std::path::PathBuf;

use nerve_contracts::ToolExecutionResult;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::ToolError;
use crate::compat_js::PolicyHost;
pub use queue::FileQueue;

/// What the file tools need. One `files` queue and one `libraries` host serve the server.
#[derive(Clone)]
pub struct FileContext {
    pub cwd: PathBuf,
    pub files: FileQueue,
    /// Runs the diff library. Use another host than permission checks, so that a large
    /// diff does not delay them.
    pub libraries: PolicyHost,
    pub cancel: CancellationToken,
}

/// A result with one text block.
fn text_result(
    path: &std::path::Path,
    content: String,
    details: Option<Value>,
) -> Result<ToolExecutionResult, ToolError> {
    let mut result = json!({
        "path": path.to_string_lossy(),
        "content": content,
        "contentBlocks": [{ "type": "text", "text": content }],
    });
    if let Some(details) = details {
        result["details"] = details;
    }
    from_json(result)
}

fn from_json(result: Value) -> Result<ToolExecutionResult, ToolError> {
    serde_json::from_value(result).map_err(|error| ToolError::message(error.to_string()))
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
