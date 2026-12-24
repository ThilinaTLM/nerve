//! Which suffix of a history stays verbatim. Nothing is written here.

use crate::context::{
    ProjectionOptions, build_model_messages, estimate_path_usage, estimate_retained_tokens,
    project_model_messages, select_context_events,
};
use crate::error::{Error, Result};
use crate::event::Event;
use nerve_contracts::ConversationEventType;
use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct Preparation {
    pub first_kept_event_id: String,
    pub messages_to_summarize: Vec<Value>,
    pub previous_summary: Option<String>,
    pub tokens_before: u64,
    pub retained_tokens: u64,
}

fn interrupted(message: &Value) -> bool {
    matches!(message["stopReason"].as_str(), Some("error" | "aborted"))
}

fn tool_calls(message: &Value) -> impl Iterator<Item = &str> {
    message["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "toolCall")
        .filter_map(|block| block["id"].as_str())
}

/// The index of the first message to keep, or `None` when pending work forbids a cut.
/// A retained suffix starts at a user or assistant message with every earlier call closed.
pub(crate) fn cut_point(messages: &[Value], keep_recent_tokens: u64) -> Result<Option<usize>> {
    let mut known = HashSet::new();
    let mut pending = HashSet::new();
    let mut boundaries = Vec::new();
    for (index, message) in messages.iter().enumerate() {
        match message["role"].as_str() {
            Some(role @ ("user" | "assistant")) => {
                pending.clear();
                let calls = role == "assistant" && tool_calls(message).next().is_some();
                // Interrupted calls have synthetic results, so their span is kept whole.
                let replayed = role != "assistant" || calls || !interrupted(message);
                if replayed {
                    boundaries.push(index);
                }
                if role == "assistant" && replayed {
                    for id in tool_calls(message) {
                        pending.insert(id);
                        known.insert(id);
                    }
                }
            }
            Some("toolResult") => {
                let id = message["toolCallId"].as_str().unwrap_or_default();
                if !known.contains(id) {
                    return Err(Error::conflict("Cannot compact an orphan tool result."));
                }
                pending.remove(id);
            }
            _ => {}
        }
    }
    if !pending.is_empty() || boundaries.is_empty() {
        return Ok(None);
    }
    let mut cut = boundaries.last().copied().unwrap_or_default();
    let mut boundary = boundaries.iter().rev().peekable();
    let mut tokens = 0;
    let mut kept = false;
    for index in (0..messages.len()).rev() {
        tokens += estimate_retained_tokens(std::slice::from_ref(&messages[index]));
        if boundary.peek() != Some(&&index) {
            continue;
        }
        boundary.next();
        if kept && tokens > keep_recent_tokens {
            break;
        }
        cut = index;
        kept = true;
        if tokens > keep_recent_tokens {
            break;
        }
    }
    Ok(Some(cut))
}

/// Plans a suffix that keeps every assistant and its results together in event order.
pub fn prepare(
    path: &[Event],
    keep_recent_tokens: u64,
    options: &ProjectionOptions,
) -> Result<Option<Preparation>> {
    let (compaction, events) = select_context_events(path)?;
    if events.is_empty() {
        return Ok(None);
    }
    let previous_summary = compaction.map(|event| event.text("summary").unwrap_or_default());
    let events: Vec<Event> = events.into_iter().cloned().collect();
    let projected = project_model_messages(&events, options)?;
    if projected.is_empty() {
        return Ok(None);
    }
    let messages: Vec<Value> = projected.iter().map(|item| item.message.clone()).collect();
    let Some(first) = cut_point(&messages, keep_recent_tokens)? else {
        return Ok(None);
    };
    let position = |id: &str| events.iter().position(|event| event.id == id);
    let mut cut = position(&projected[first].event.id).unwrap_or_default();
    // Responses are projected next to their assistant but stored in completion order: a
    // retained response may not leave its assistant in summarized history.
    loop {
        let previous = cut;
        for event in &events[previous..] {
            if event.kind == ConversationEventType::ToolCallResponse
                && event.text("origin") == Some("model")
                && let Some(assistant) = event.text("assistantEventId").and_then(position)
            {
                cut = cut.min(assistant);
            }
        }
        if cut == previous {
            break;
        }
    }
    if cut == 0 {
        return Ok(None);
    }
    let messages_to_summarize = build_model_messages(&events[..cut], options)?;
    if messages_to_summarize.is_empty() {
        return Ok(None);
    }
    Ok(Some(Preparation {
        first_kept_event_id: events[cut].id.clone(),
        messages_to_summarize,
        previous_summary: previous_summary.map(str::to_owned),
        tokens_before: estimate_path_usage(path, options)?,
        retained_tokens: estimate_retained_tokens(&build_model_messages(&events[cut..], options)?),
    }))
}
