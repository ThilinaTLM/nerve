//! The tools that run inside the server.

mod atomic;
pub mod cwd;
pub mod edit;
mod files;
pub mod ls;
pub mod path;
pub mod process;
pub mod python;
mod queue;
pub mod read;
pub mod search;
pub mod web;
pub mod write;

use std::path::PathBuf;

use nerve_contracts::ToolExecutionResult;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::ToolError;
use crate::compat_js::PolicyHost;
use crate::output::BoundedText;
pub use atomic::rename as replace_file;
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

/// A non-negative whole number argument.
fn number(value: &Value, fallback: usize) -> usize {
    value
        .as_f64()
        .filter(|n| n.is_finite())
        .map_or(fallback, |n| n.max(0.0).floor() as usize)
}

/// The `truncation` and `outputLimits.execution` details of a cut.
fn cut_details(bounded: &BoundedText) -> Result<(Value, Value), ToolError> {
    let boundary =
        serde_json::to_value(bounded).map_err(|error| ToolError::message(error.to_string()))?;
    let mut snapshot = boundary.clone();
    if let Some(snapshot) = snapshot.as_object_mut() {
        let order = [
            "truncated",
            "direction",
            "originalBytes",
            "displayedBytes",
            "omittedBytes",
            "originalChars",
            "displayedChars",
            "omittedChars",
            "originalLines",
            "displayedLines",
            "omittedLines",
            "truncatedLines",
            "maxBytes",
            "maxLines",
            "maxLineChars",
            "partialLine",
        ];
        *snapshot = order
            .iter()
            .filter_map(|key| Some(((*key).to_owned(), snapshot.get(*key)?.clone())))
            .collect();
    }
    Ok((boundary, snapshot))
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
