//! Messages of `crates/nerve-pi/sidecar/protocol/schema.json`. pi's own objects (models, messages,
//! tools, credentials) stay ordered JSON: their key order and unknown members matter for
//! prompt caching and replay.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const PROTOCOL_VERSION: u32 = 1;

/// pi's `ModelsError` codes plus the sidecar's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    BadRequest,
    Unsupported,
    Auth,
    Oauth,
    Provider,
    Stream,
    ModelSource,
    Cancelled,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireError {
    pub code: ErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    pub protocol: u32,
    pub version: String,
    pub pi_version: String,
    pub warming: WarmingLimits,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WarmingLimits {
    pub max_age_ms: u64,
    pub max_idle_age_ms: u64,
}

/// What pi resolved for a request.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestAuth {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// Ordered JSON: header order reaches the provider.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<serde_json::Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// Absent when off or when the model does not reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_continuation: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum StreamEvent {
    Start,
    TextDelta {
        content_index: usize,
        delta: String,
    },
    ThinkingDelta {
        content_index: usize,
        delta: String,
    },
    ToolcallStart {
        content_index: usize,
        id: String,
        name: String,
    },
    /// `id` and `name` only when changed since the last event of this block.
    ToolcallDelta {
        content_index: usize,
        delta: String,
        id: Option<String>,
        name: Option<String>,
    },
}

impl StreamEvent {
    /// Appends `next` when both are deltas of the same block; else gives it back.
    pub(crate) fn merge(&mut self, next: StreamEvent) -> Result<(), StreamEvent> {
        use StreamEvent::{TextDelta, ThinkingDelta, ToolcallDelta};
        match (self, next) {
            (
                TextDelta {
                    content_index,
                    delta,
                },
                TextDelta {
                    content_index: other,
                    delta: more,
                },
            )
            | (
                ThinkingDelta {
                    content_index,
                    delta,
                },
                ThinkingDelta {
                    content_index: other,
                    delta: more,
                },
            ) if *content_index == other => delta.push_str(&more),
            (
                ToolcallDelta {
                    content_index,
                    delta,
                    ..
                },
                ToolcallDelta {
                    content_index: other,
                    delta: more,
                    id: None,
                    name: None,
                },
            ) if *content_index == other => delta.push_str(&more),
            (_, next) => return Err(next),
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Classification {
    pub retryable: bool,
    pub context_overflow: bool,
}

/// The result of `stream`.
#[derive(Debug, Clone, Deserialize)]
pub struct StreamResult {
    pub message: Value,
    pub classification: Classification,
}
