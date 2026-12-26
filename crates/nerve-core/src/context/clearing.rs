//! When older tool output leaves the provider-visible history. Sizes are estimated tokens.
//!
//! Clearing rewrites earlier messages, so the provider re-caches everything after the first
//! cleared result, so it happens in batches.

use super::estimate::estimate_message_tokens;
use super::projection::Projected;
use crate::event::Event;
use nerve_compat::json::WholeNumber as _;
use nerve_compat::utf16;
use nerve_contracts::ToolOutputClearingMode;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearingPolicy {
    /// The newest tool output, up to this size, always stays intact.
    pub protect_tokens: u64,
    /// Results smaller than this are never cleared; their stub would save little.
    pub min_result_tokens: u64,
    /// A batch must free at least this much, so the cached prefix changes rarely.
    pub min_batch_tokens: u64,
}

/// Policies per setting mode, from replaying ~1,000 real conversations.
pub fn clearing_policy(mode: ToolOutputClearingMode) -> Option<ClearingPolicy> {
    let policy = |protect_tokens, min_batch_tokens| ClearingPolicy {
        protect_tokens,
        min_result_tokens: 200,
        min_batch_tokens,
    };
    match mode {
        ToolOutputClearingMode::Off => None,
        ToolOutputClearingMode::Conservative => Some(policy(20_000, 20_000)),
        ToolOutputClearingMode::Balanced => Some(policy(10_000, 20_000)),
        ToolOutputClearingMode::Aggressive => Some(policy(5_000, 10_000)),
    }
}

/// Stub size used for planning; the real stub is built only for cleared results.
const STUB_TOKENS: u64 = 60;
const STATUS_LINE_MAX_CHARS: usize = 120;

/// Indices of tool results to replace with a stub. It replays the decision at every earlier
/// request (each assistant message) so results cleared then stay cleared now.
pub fn plan_clearing(projected: &[Projected<'_>], policy: ClearingPolicy) -> BTreeSet<usize> {
    let tokens: Vec<u64> = projected
        .iter()
        .map(|item| estimate_message_tokens(&item.message))
        .collect();
    let mut results = Vec::new();
    let mut clearable = BTreeSet::new();
    let mut clearable_tokens = 0;
    for (index, item) in projected.iter().enumerate() {
        if item.message["role"] != "toolResult" {
            continue;
        }
        results.push(index);
        if is_clearable(item) && tokens[index] >= policy.min_result_tokens {
            clearable.insert(index);
            clearable_tokens += tokens[index];
        }
    }
    let mut cleared = BTreeSet::new();
    if clearable_tokens < policy.min_batch_tokens {
        return cleared;
    }
    let boundaries = projected
        .iter()
        .enumerate()
        .filter(|(_, item)| item.message["role"] == "assistant")
        .map(|(index, _)| index)
        .chain([projected.len()]);
    for boundary in boundaries {
        // The newest results stay, including the one that crosses the protected size.
        let mut protected = 0;
        let mut prunable = Vec::new();
        for &index in results.iter().rev() {
            if index >= boundary {
                continue;
            }
            if protected < policy.protect_tokens {
                protected += if cleared.contains(&index) {
                    STUB_TOKENS
                } else {
                    tokens[index]
                };
                continue;
            }
            if clearable.contains(&index) && !cleared.contains(&index) {
                prunable.push(index);
            }
        }
        let freed: u64 = prunable
            .iter()
            .map(|&index| tokens[index].saturating_sub(STUB_TOKENS))
            .sum();
        if prunable.is_empty() || freed < policy.min_batch_tokens {
            continue;
        }
        cleared.extend(prunable);
    }
    cleared
}

fn profile(event: &Event) -> Option<&str> {
    event.payload["agentProjectionSnapshot"]["profile"].as_str()
}

fn blocks(event: &Event) -> impl Iterator<Item = &Value> {
    let blocks = event.payload["agentProjection"].as_array();
    blocks.into_iter().flatten()
}

fn is_clearable(item: &Projected<'_>) -> bool {
    // Answers and sub-agent reports are the agent's only copy of decisions it acts on.
    if matches!(
        profile(item.event),
        Some("human_response" | "delegation_report")
    ) {
        return false;
    }
    // Images have no single readable file to point back to.
    item.event.text("toolCallId").is_some()
        && blocks(item.event).all(|block| block["type"] == "text")
}

/// Replacement content for a cleared result: size, recovery path and the process status line.
pub fn cleared_tool_output_text(response: &Event, output_path: Option<&str>) -> String {
    let text = blocks(response)
        .map(|block| block["text"].as_str().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n");
    let snapshot = &response.payload["agentProjectionSnapshot"];
    let bytes = snapshot["originalTextBytes"]
        .whole_u64()
        .unwrap_or(text.len() as u64);
    let lines = snapshot["originalTextLines"]
        .whole_u64()
        .unwrap_or(text.split('\n').count() as u64);
    let recovery = match output_path {
        Some(path) => format!("Full output: {path}"),
        None => "Run the call again if you need it.".to_owned(),
    };
    let size = nerve_compat::number::format_byte_size(bytes);
    let notice =
        format!("[Older tool output cleared from context: {size}, {lines} lines. {recovery}]");
    // Their projection ends with the process footer (`exit 1 · 12.4s`).
    let status = matches!(profile(response), Some("process_output" | "script_output"))
        .then(|| nerve_compat::text::trim_end(&text).rsplit('\n').next())
        .flatten();
    match status {
        Some(status) if !status.is_empty() && utf16::len(status) <= STATUS_LINE_MAX_CHARS => {
            format!("{notice}\n{status}")
        }
        _ => notice,
    }
}
