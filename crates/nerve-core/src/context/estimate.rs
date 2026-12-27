//! Token estimates: UTF-16 length / 4, images 4800 characters.

use super::projection::{ProjectionOptions, build_model_messages, select_context_events};
use crate::error::Result;
use crate::event::Event;
use nerve_compat::utf16;
use nerve_contracts::ConversationEventType as Kind;
use serde_json::Value;

const IMAGE_CHARS: usize = 4800;

fn len(value: &Value) -> usize {
    value.as_str().map_or(0, utf16::len)
}

fn content_chars(content: &Value) -> usize {
    match content {
        Value::String(text) => utf16::len(text),
        Value::Array(blocks) => blocks
            .iter()
            .map(|block| match block["type"].as_str() {
                Some("text") => len(&block["text"]),
                Some("image") => IMAGE_CHARS,
                _ => 0,
            })
            .sum(),
        _ => 0,
    }
}

/// One provider message.
pub fn estimate_message_tokens(message: &Value) -> u64 {
    let chars = match message["role"].as_str() {
        Some("user" | "toolResult") => content_chars(&message["content"]),
        Some("assistant") => message["content"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|block| match block["type"].as_str() {
                Some("text") => len(&block["text"]),
                Some("thinking") => len(&block["thinking"]),
                Some("toolCall") => {
                    len(&block["name"])
                        + utf16::len(&nerve_compat::json::stringify_value(&block["arguments"]))
                }
                _ => 0,
            })
            .sum(),
        _ => 0,
    };
    chars.div_ceil(4) as u64
}

/// The content that is replayed, with signatures estimated from output usage.
fn retained_message_tokens(message: &Value) -> u64 {
    let visible = estimate_message_tokens(message);
    if message["role"] != "assistant" {
        return visible;
    }
    let signatures: usize = message["content"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|block| match block["type"].as_str() {
            Some("thinking") => len(&block["thinkingSignature"]),
            Some("toolCall") => len(&block["thoughtSignature"]),
            _ => 0,
        })
        .sum();
    if signatures == 0 {
        return visible;
    }
    let positive = |value: &Value| {
        value
            .as_f64()
            .filter(|value| value.is_finite() && *value > 0.0)
            .map_or(0, |value| value.ceil() as u64)
    };
    let output = positive(&message["usage"]["output"]);
    let reasoning = positive(&message["usage"]["reasoning"]);
    // Ciphertext length is only a fallback when the provider reported no usable output.
    let fallback = if output > 0 {
        output
    } else {
        visible + (signatures as u64).div_ceil(4)
    };
    fallback.max(visible).max(reasoning)
}

pub fn estimate_retained_tokens(messages: &[Value]) -> u64 {
    messages.iter().map(retained_message_tokens).sum()
}

fn usage_total(usage: &Value) -> u64 {
    let number = |key: &str| usage[key].as_f64().unwrap_or(0.0);
    let total = number("totalTokens");
    let total = if total != 0.0 {
        total
    } else {
        number("input") + number("output") + number("cacheRead") + number("cacheWrite")
    };
    total as u64
}

fn succeeded(message: &Value) -> bool {
    !matches!(message["stopReason"].as_str(), Some("error" | "aborted"))
}

/// The last successful usage plus an estimate of what followed it.
pub fn estimate_messages(messages: &[Value]) -> u64 {
    let found = messages.iter().enumerate().rev().find(|(_, message)| {
        message["role"] == "assistant" && succeeded(message) && message["usage"].is_object()
    });
    match found {
        Some((index, message)) => {
            usage_total(&message["usage"]) + estimate_retained_tokens(&messages[index + 1..])
        }
        None => estimate_retained_tokens(messages),
    }
}

/// Context tokens of a path. After a compaction old usage describes the old context, so it
/// is a pure estimate until a new response has usage.
pub fn estimate_path_usage(path: &[Event], options: &ProjectionOptions) -> Result<u64> {
    let messages = build_model_messages(path, options)?;
    let (compaction, _) = select_context_events(path)?;
    let Some(compaction) = compaction else {
        return Ok(estimate_messages(&messages));
    };
    let fresh = path
        .iter()
        .skip_while(|event| event.id != compaction.id)
        .skip(1)
        .any(|event| {
            event.kind == Kind::AssistantMessage
                && event.payload["usage"]["totalTokens"]
                    .as_f64()
                    .is_some_and(|total| total > 0.0)
                && succeeded(&event.payload)
        });
    Ok(if fresh {
        estimate_messages(&messages)
    } else {
        estimate_retained_tokens(&messages)
    })
}
