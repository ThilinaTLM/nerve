//! The model-facing text of `subagent_status`.

use super::report::last_message_label;
use crate::background::{collapse_space, millis};
use crate::event::Event;
use nerve_compat::{number, text, utf16};
use nerve_contracts::{AsyncBash, ContextUsage, ConversationEventType, ToolCall};
use serde_json::{Map, Value};

const LINE_LIMIT: usize = 120;
const ACTIVITY_ITEMS: usize = 6;

pub(crate) struct ChildStatus {
    pub name: String,
    pub profile: Option<String>,
    pub model: String,
    /// `running`, `waiting`, `idle`, `stopped`, `failed` or `interrupted`.
    pub state: &'static str,
    pub background: Vec<AsyncBash>,
    pub context: ContextUsage,
    /// Time of the child's latest event.
    pub last_activity_at: Option<String>,
    /// Start of the open execution, when one is running.
    pub running_since: Option<String>,
}

pub(crate) fn duration(ms: i64) -> String {
    let seconds = (ms as f64 / 1000.0).round().max(0.0) as i64;
    if seconds < 60 {
        return format!("{seconds}s");
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{minutes}m");
    }
    let hours = minutes / 60;
    match minutes % 60 {
        0 => format!("{hours}h"),
        rest => format!("{hours}h{rest}m"),
    }
}

pub(crate) fn background_label(count: usize) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} background command{plural}")
}

/// Cuts to `limit` UTF-16 units with an ellipsis.
fn clip(line: String, limit: usize) -> String {
    if utf16::len(&line) > limit {
        format!("{}…", utf16::slice(&line, 0, Some(limit as i64 - 1)))
    } else {
        line
    }
}

pub(crate) fn one_line(value: &str, limit: usize) -> String {
    clip(text::trim(&collapse_space(value)).to_owned(), limit)
}

pub(crate) fn background_lines(commands: &[AsyncBash], now: i64) -> Vec<String> {
    commands
        .iter()
        .map(|command| {
            format!(
                "\"{}\" running {}",
                one_line(&command.command, 60),
                duration(now - millis(&command.started_at))
            )
        })
        .collect()
}

fn state_label(child: &ChildStatus) -> String {
    if child.state == "idle" && !child.background.is_empty() {
        format!("waiting: {}", background_label(child.background.len()))
    } else {
        child.state.to_owned()
    }
}

fn age(child: &ChildStatus, now: i64) -> String {
    let Some(last) = &child.last_activity_at else {
        return "no activity".into();
    };
    let text = duration(now - millis(last));
    if child.state == "running" {
        format!("active {text} ago")
    } else {
        format!("{text} ago")
    }
}

fn compact_tokens(tokens: u64) -> String {
    if tokens >= 1000 {
        let tenths = (tokens as f64 / 100.0).round() / 10.0;
        format!("{}k", number::to_js_string(tenths))
    } else {
        tokens.to_string()
    }
}

/// One line per sub-agent, newest activity first.
pub(crate) fn status_list(mut children: Vec<ChildStatus>, now: i64) -> String {
    if children.is_empty() {
        return "No sub-agents.".into();
    }
    children.sort_by(|a, b| b.last_activity_at.cmp(&a.last_activity_at));
    children
        .iter()
        .map(|child| {
            let context = match child.context.percent {
                Some(percent) => format!("ctx {}%", number::to_js_string(percent)),
                None => "ctx n/a".into(),
            };
            [
                child.name.clone(),
                child.profile.clone().unwrap_or_else(|| "unknown".into()),
                state_label(child),
                context,
                age(child, now),
            ]
            .join(" · ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn header(child: &ChildStatus, now: i64) -> String {
    let tokens = compact_tokens(child.context.tokens.unwrap_or(0));
    let context = match child.context.context_window {
        0 => format!("ctx {tokens}"),
        window => format!("ctx {tokens}/{}", compact_tokens(window)),
    };
    let mut parts = vec![
        child.name.clone(),
        child.profile.clone().unwrap_or_else(|| "unknown".into()),
        child.model.clone(),
        state_label(child),
        context,
    ];
    if let Some(since) = &child.running_since {
        parts.push(format!("run {}", duration(now - millis(since))));
    }
    parts.join(" · ")
}

/// One sub-agent with what it last said or is doing.
pub(crate) fn named_status(
    child: &ChildStatus,
    final_response: &str,
    failure: Option<&str>,
    activity: Vec<String>,
    now: i64,
) -> String {
    let mut lines = vec![header(child, now)];
    let response = |finished| {
        [
            last_message_label(finished).to_owned(),
            final_response.to_owned(),
        ]
    };
    match child.state {
        "running" | "waiting" => {
            lines.push("Recent activity:".into());
            if activity.is_empty() {
                lines.push("(none yet)".into());
            }
            lines.extend(activity);
        }
        "failed" | "interrupted" | "stopped" => {
            lines.push(if child.state == "failed" {
                format!("Outcome: failed: {}", failure.unwrap_or("unknown error"))
            } else {
                format!("Outcome: {}", child.state)
            });
            if !final_response.is_empty() {
                lines.extend(response(false));
            }
        }
        _ => {
            if final_response.is_empty() {
                lines.push("No response yet.".into());
            } else {
                lines.extend(response(true));
            }
            lines.extend(background_lines(&child.background, now));
        }
    }
    lines.join("\n")
}

fn argument_summary(args: &Map<String, Value>) -> String {
    const KEYS: [&str; 8] = [
        "path", "file", "filePath", "command", "pattern", "query", "url", "name",
    ];
    for key in KEYS {
        if let Some(value) = args.get(key).and_then(Value::as_str)
            && !value.is_empty()
        {
            return if key == "command" {
                format!("\"{}\"", one_line(value, 60))
            } else {
                one_line(value, 60)
            };
        }
    }
    String::new()
}

/// The last activity items, oldest first: finished calls, assistant text, then calls still
/// running. `events` are oldest first.
pub(crate) fn recent_activity(events: &[Event], open: &[ToolCall], now: i64) -> Vec<String> {
    let mut items = Vec::new();
    let empty = Map::new();
    for event in events {
        if event.kind == ConversationEventType::ToolCallResponse {
            let mark = if event.text("outcome") == Some("completed") {
                "✓"
            } else {
                "✗"
            };
            let args = event.payload["arguments"].as_object().unwrap_or(&empty);
            let line = format!(
                "{mark} {} {}",
                event.text("toolName").unwrap_or_default(),
                argument_summary(args)
            );
            items.push(clip(text::trim(&line).to_owned(), LINE_LIMIT));
        } else if event.kind == ConversationEventType::AssistantMessage {
            let said: Vec<&str> = event.payload["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect();
            let said = said.join(" ");
            if !text::trim(&said).is_empty() {
                items.push(clip(
                    format!("text: \"{}\"", one_line(&said, 80)),
                    LINE_LIMIT,
                ));
            }
        }
    }
    for call in open {
        let summary = argument_summary(&call.arguments);
        let age = duration(now - millis(&call.updated_at));
        let line = if summary.is_empty() {
            format!("… {} ({age})", call.tool_name)
        } else {
            format!("… {} {summary} ({age})", call.tool_name)
        };
        items.push(clip(line, LINE_LIMIT));
    }
    let skip = items.len().saturating_sub(ACTIVITY_ITEMS);
    items.split_off(skip)
}

#[cfg(test)]
#[path = "tests/status.rs"]
mod tests;
