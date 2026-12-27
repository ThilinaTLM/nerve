//! The summary request: the history as bounded text, the text budget and the structural
//! checks on the answer.

use super::prompts::{SUMMARY_PROMPT, UPDATE_PROMPT};
use crate::error::{Error, Result};
use nerve_compat::{json, text, utf16};
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

const TOOL_RESULT_UNITS: usize = 2000;

pub const REQUIRED_HEADINGS: [&str; 8] = [
    "Goal",
    "Requirements and Constraints",
    "Work Completed",
    "Work Remaining",
    "Key Decisions",
    "Current Working State",
    "Continuation Plan",
    "Critical References",
];

// Single-class tokens keep matching linear on large, attacker-shaped tool output.
static REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?:artifact|file)://[^\s)]+|[A-Za-z]:[\\/][0-9A-Za-z_.@+~\\/-]*|[0-9A-Za-z_.@+~/-]+",
    )
    .expect("the reference pattern is valid")
});

fn path_reference(token: &str) -> Option<String> {
    if token.contains("://") {
        return Some(token.to_owned());
    }
    let bytes = token.as_bytes();
    let drive = bytes.len() > 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    let segments: Vec<&str> = token.split(|c| c == '/' || (drive && c == '\\')).collect();
    let absolute = segments[0].is_empty() || drive;
    let parts: Vec<&str> = segments
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    if drive {
        return (parts.len() > 1).then(|| parts.join("/"));
    }
    if parts.len() < if absolute { 1 } else { 2 } {
        return None;
    }
    let root = if absolute { "/" } else { "" };
    Some(format!("{root}{}", parts.join("/")))
}

fn references(text: &str) -> String {
    let mut seen = HashSet::new();
    let found: Vec<String> = REFERENCE
        .find_iter(text)
        .filter_map(|token| path_reference(token.as_str()))
        .filter(|reference| seen.insert(reference.clone()))
        .take(40)
        .collect();
    found.join("\n")
}

fn truncate(text: &str) -> String {
    let length = utf16::len(text);
    if length <= TOOL_RESULT_UNITS {
        return text.to_owned();
    }
    format!(
        "{}\n\n[... {} more characters truncated; omitted evidence does not prove success]\n[Path/artifact references from full evidence]\n{}",
        utf16::slice(text, 0, Some(TOOL_RESULT_UNITS as i64)),
        length - TOOL_RESULT_UNITS,
        references(text)
    )
}

fn texts<'a>(content: &'a Value, key: &'static str) -> impl Iterator<Item = &'a str> {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter(move |block| block["type"] == key)
        .filter_map(move |block| block[key].as_str())
}

fn is_turn(message: &Value) -> bool {
    matches!(message["role"].as_str(), Some("user" | "assistant"))
}

/// Model messages as bounded plain text.
pub fn serialize_conversation(messages: &[Value]) -> String {
    let results: HashMap<&str, &Value> = messages
        .iter()
        .filter(|message| message["role"] == "toolResult")
        .map(|message| (message["toolCallId"].as_str().unwrap_or_default(), message))
        .collect();
    let mut parts = Vec::new();
    for (index, message) in messages.iter().enumerate() {
        let content = &message["content"];
        match message["role"].as_str() {
            Some("user") => {
                let content = match content.as_str() {
                    Some(content) => content.to_owned(),
                    None => texts(content, "text").collect(),
                };
                if !content.is_empty() {
                    parts.push(format!("[User]: {content}"));
                }
            }
            Some("assistant") => {
                let closed = messages[index + 1..].iter().any(is_turn);
                let interrupted =
                    matches!(message["stopReason"].as_str(), Some("error" | "aborted"));
                let mut calls = Vec::new();
                for block in content.as_array().into_iter().flatten() {
                    if block["type"] != "toolCall" {
                        continue;
                    }
                    let arguments: Vec<String> = block["arguments"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .map(|(key, value)| format!("{key}={}", json::stringify_value(value)))
                        .collect();
                    let id = block["id"].as_str().unwrap_or_default();
                    let outcome = match results.get(id) {
                        Some(result) if result["isError"] == true => "error",
                        Some(_) => "success",
                        None if interrupted || !closed => "unknown",
                        None => "abandoned (no recorded result on this path)",
                    };
                    calls.push(format!(
                        "id={id} name={} outcome={outcome} arguments=({})",
                        block["name"].as_str().unwrap_or_default(),
                        truncate(&arguments.join(", "))
                    ));
                }
                let thinking: Vec<&str> = texts(content, "thinking").collect();
                if !thinking.is_empty() {
                    let joined = truncate(&thinking.join("\n"));
                    parts.push(format!("[Assistant thinking]: {joined}"));
                }
                let said: Vec<&str> = texts(content, "text").collect();
                if !said.is_empty() {
                    parts.push(format!("[Assistant]: {}", truncate(&said.join("\n"))));
                }
                if !calls.is_empty() {
                    parts.push(format!("[Assistant tool calls]: {}", calls.join("; ")));
                }
            }
            Some("toolResult") => {
                let mut evidence = truncate(&texts(content, "text").collect::<String>());
                if evidence.is_empty() {
                    evidence = "(no text evidence)".into();
                }
                parts.push(format!(
                    "[Tool result id={} name={} outcome={}]: {evidence}",
                    message["toolCallId"].as_str().unwrap_or_default(),
                    message["toolName"].as_str().unwrap_or_default(),
                    if message["isError"] == true {
                        "error"
                    } else {
                        "success"
                    }
                ));
            }
            _ => {}
        }
    }
    parts.join("\n\n")
}

/// The text budget differs from the completion budget: a completion may reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub target: u64,
    pub ceiling: u64,
    pub completion_tokens: u64,
}

pub fn budget(reserve_tokens: u64, model_max_tokens: Option<f64>) -> Result<Budget> {
    if reserve_tokens == 0 {
        return Err(Error::conflict("Invalid compaction summary budget."));
    }
    let mut completion = (reserve_tokens as f64 * 0.8).floor() as u64;
    if let Some(max) = model_max_tokens.filter(|max| *max > 0.0) {
        completion = completion.min(max.floor() as u64);
    }
    let ceiling = completion.min(4_000);
    if ceiling < 512 {
        return Err(Error::conflict("Compaction summary budget is too small."));
    }
    Ok(Budget {
        target: ceiling.min(3_000),
        ceiling,
        completion_tokens: completion,
    })
}

/// Structural checks cannot establish fidelity, but reject unsafe drafts.
pub fn defects(summary: &str, ceiling: u64, stop_reason: Option<&str>) -> Vec<String> {
    let mut defects = Vec::new();
    if text::trim(summary).is_empty() {
        defects.push("empty checkpoint".to_owned());
    }
    if stop_reason == Some("length") {
        defects.push("completion was truncated".into());
    }
    if (utf16::len(summary) as u64).div_ceil(4) > ceiling {
        defects.push(format!("exceeds {ceiling} estimated text tokens"));
    }
    // (title, start of the heading, end of the heading)
    let mut headings = Vec::new();
    let mut at = 0;
    for line in summary.split_inclusive('\n') {
        let body = line.strip_suffix('\n').unwrap_or(line);
        let title = body.strip_prefix("## ");
        if let Some(title) = title.map(|title| title.strip_suffix('\r').unwrap_or(title))
            && !title.is_empty()
            && !title.contains('\r')
        {
            headings.push((text::trim(title), at, at + body.len()));
        }
        at += line.len();
    }
    if !headings
        .iter()
        .map(|heading| heading.0)
        .eq(REQUIRED_HEADINGS)
    {
        defects.push("use each required heading exactly once, in order".into());
    }
    for (index, heading) in headings.iter().enumerate() {
        let end = headings.get(index + 1).map_or(summary.len(), |next| next.1);
        if text::trim(&summary[heading.2..end]).is_empty() {
            defects.push(format!("empty section at position {}", index + 1));
        }
    }
    defects
}

/// The user message of the first summary request.
pub fn prompt(messages: &[Value], previous: Option<&str>, budget: Budget) -> String {
    let previous = previous.filter(|previous| !previous.is_empty());
    let mut prompt = format!(
        "<conversation>\n{}\n</conversation>\n\n",
        serialize_conversation(messages)
    );
    if let Some(previous) = previous {
        prompt.push_str(&format!(
            "<previous-summary>\n{previous}\n</previous-summary>\n\n"
        ));
    }
    let base = if previous.is_some() {
        UPDATE_PROMPT
    } else {
        SUMMARY_PROMPT
    };
    prompt.push_str(&format!(
        "{base}\n\nTarget at most {} estimated text tokens; hard ceiling {} (approximately four characters per token). Shorter is welcome. Preserve active constraints and unfinished state first. These limits apply to the entire checkpoint.",
        budget.target, budget.ceiling
    ));
    prompt
}

/// The request that repairs a draft with defects.
pub fn repair_prompt(prompt: &str, draft: &str, defects: &[String], budget: Budget) -> String {
    format!(
        "{prompt}\n\n<draft-summary>\n{}\n</draft-summary>\n\nRewrite the entire checkpoint under the target, preserving active constraints and unfinished work first. Repair these defects: {}. Do not append sections to the draft.",
        utf16::slice(draft, 0, Some((budget.ceiling * 4) as i64)),
        defects.join("; ")
    )
}
