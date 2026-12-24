//! Compaction: the operation the client watches, and how a summary is planned and written.

pub mod operations;

use serde_json::Value;

/// Ported with the compaction package.
pub(crate) fn should_compact(_tokens: u64, _model: &Value, _settings: &Value) -> bool {
    false
}
