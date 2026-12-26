//! Reading a stored tool result (`resultPreview`): the envelope, the output
//! text and the shared pieces of the per-tool details. Ported from
//! `tools/views/tool-view-helpers.ts`.

use nerve_client::contracts::{
    StoredToolResult, StoredToolResultContentBlocksItem as ContentBlock, ToolOutputLimits,
    TruncationDetails,
};
use serde_json::{Map, Value};

/// Lines or items shown in the bounded transcript preview.
pub const COLLAPSED_LINES: usize = 6;
/// Extra lines above a live collapsed tail, clipped by the box, so a line
/// slide never exposes an empty band.
pub const SLIDE_OVERSCAN_LINES: usize = 4;
/// Longest grep match text kept.
const GREP_MATCH_TEXT_MAX: usize = 260;

/// Splits text into logical lines; one final `\n` terminates the last line
/// rather than starting another.
pub fn split_logical_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.strip_suffix('\n')
        .unwrap_or(text)
        .split('\n')
        .collect()
}

pub fn count_logical_lines(text: Option<&str>) -> usize {
    text.map_or(0, |t| split_logical_lines(t).len())
}

/// The last `count` logical lines, without splitting every earlier line.
pub fn tail_logical_text(text: &str, count: usize) -> &str {
    if text.is_empty() || count == 0 {
        return if count == 0 { "" } else { text };
    }
    let content_end = if text.ends_with('\n') {
        text.len() - 1
    } else {
        text.len()
    };
    let mut remaining = count;
    for (index, byte) in text.as_bytes()[..content_end].iter().enumerate().rev() {
        if *byte != b'\n' {
            continue;
        }
        remaining -= 1;
        if remaining == 0 {
            return &text[index + 1..content_end];
        }
    }
    text
}

/// An object, or JSON text holding one; empty otherwise.
pub fn as_record(value: &Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map.clone(),
        Value::String(text) if text.trim_start().starts_with('{') => {
            match serde_json::from_str::<Value>(text) {
                Ok(Value::Object(map)) => map,
                _ => Map::new(),
            }
        }
        _ => Map::new(),
    }
}

pub fn string_field(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_string)
}

fn text_blocks(value: &Value) -> Option<String> {
    let blocks = value.as_array()?;
    let texts: Vec<&str> = blocks
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|b| b.get("text").and_then(Value::as_str))
        .collect();
    (!texts.is_empty()).then(|| texts.join("\n"))
}

/// An agent-style result (`{ content: [{type: "text"}], details }`) in the
/// execution result's shape.
fn from_agent_result(record: &Map<String, Value>) -> Option<Value> {
    let content = text_blocks(record.get("content")?)?;
    let mut result = Map::new();
    result.insert("content".into(), Value::String(content));
    if let Some(blocks @ Value::Array(_)) = record.get("content") {
        result.insert("contentBlocks".into(), blocks.clone());
    }
    let details = record.get("details").map(as_record).unwrap_or_default();
    for key in ["path", "entries", "matches", "stdout", "stderr", "exitCode"] {
        if let Some(value) = details.get(key) {
            result.insert(key.into(), value.clone());
        }
    }
    if let Some(details) = record.get("details") {
        result.insert("details".into(), details.clone());
    }
    Some(Value::Object(result))
}

/// The tool result a stored preview holds, or `None` for previews that are
/// not a result object (`parseToolExecutionResult`).
pub fn parse_tool_result(value: &Value) -> Option<StoredToolResult> {
    if let Ok(direct) = serde_json::from_value::<StoredToolResult>(value.clone()) {
        return Some(direct);
    }
    let record = as_record(value);
    if record.is_empty() {
        return None;
    }
    if let Some(agent) = from_agent_result(&record)
        && let Ok(parsed) = serde_json::from_value::<StoredToolResult>(agent)
    {
        return Some(parsed);
    }
    serde_json::from_value(Value::Object(record)).ok()
}

fn result_text_blocks(result: &StoredToolResult) -> Option<String> {
    let texts: Vec<&str> = result
        .content_blocks
        .iter()
        .flatten()
        .filter_map(|block| match block {
            ContentBlock::Text { text, .. } => Some(text.as_str()),
            ContentBlock::Image { .. } => None,
        })
        .collect();
    (!texts.is_empty()).then(|| texts.join("\n"))
}

fn combine_streams(stdout: Option<&str>, stderr: Option<&str>) -> Option<String> {
    if stdout.is_none() && stderr.is_none() {
        return None;
    }
    match (
        stdout.filter(|s| !s.is_empty()),
        stderr.filter(|s| !s.is_empty()),
    ) {
        (None, None) => None,
        (None, Some(stderr)) => Some(stderr.to_string()),
        (Some(stdout), None) => Some(stdout.to_string()),
        (Some(stdout), Some(stderr)) => Some(if stdout.ends_with('\n') {
            format!("{stdout}{stderr}")
        } else {
            format!("{stdout}\n{stderr}")
        }),
    }
}

/// The text a result shows as output: its content, text blocks, stdout and
/// stderr, else the live output.
pub fn result_output_text(
    result: Option<&StoredToolResult>,
    raw: &Value,
    live: Option<&str>,
) -> String {
    let raw_record = as_record(raw);
    result
        .and_then(|r| r.content.clone())
        .or_else(|| result.and_then(result_text_blocks))
        .or_else(|| raw_record.get("contentBlocks").and_then(text_blocks))
        .or_else(|| result.and_then(|r| combine_streams(r.stdout.as_deref(), r.stderr.as_deref())))
        .or_else(|| {
            combine_streams(
                raw_record.get("stdout").and_then(Value::as_str),
                raw_record.get("stderr").and_then(Value::as_str),
            )
        })
        .or_else(|| live.map(str::to_string))
        .unwrap_or_default()
}

pub fn first_text_block(raw: &Value) -> Option<String> {
    as_record(raw)
        .get("contentBlocks")?
        .as_array()?
        .iter()
        .find(|b| {
            b.get("type").and_then(Value::as_str) == Some("text")
                && b.get("text").is_some_and(Value::is_string)
        })
        .and_then(|b| b.get("text").and_then(Value::as_str))
        .map(str::to_string)
}

// --- output limits and truncation ------------------------------------------

/// A file the full output or raw result was saved to.
#[derive(Clone, Debug, PartialEq)]
pub struct OutputArtifact {
    /// `full_output`, `raw_result`, `fetched_content` or `transcript`.
    pub kind: String,
    pub path: String,
}

/// What `details.outputLimits` says about trimmed output.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutputLimits {
    pub model_truncated: bool,
    pub model_omitted_lines: Option<f64>,
    pub model_omitted_chars: Option<f64>,
    pub model_displayed_lines: Option<f64>,
    pub live_capped: bool,
    pub live_omitted_chars: Option<f64>,
    pub artifacts: Vec<OutputArtifact>,
}

pub fn output_limits(details: &Value) -> Option<OutputLimits> {
    let raw = details.as_object()?.get("outputLimits")?;
    let typed: ToolOutputLimits = serde_json::from_value(raw.clone()).ok()?;
    let artifacts = raw
        .get("artifacts")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(OutputArtifact {
                        kind: item.get("kind")?.as_str()?.to_string(),
                        path: item.get("path")?.as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(OutputLimits {
        model_truncated: typed.model.as_ref().is_some_and(|m| m.truncated),
        model_omitted_lines: typed.model.as_ref().and_then(|m| m.omitted_lines),
        model_omitted_chars: typed.model.as_ref().and_then(|m| m.omitted_chars),
        model_displayed_lines: typed.model.as_ref().and_then(|m| m.displayed_lines),
        live_capped: typed.live.as_ref().is_some_and(|l| l.capped),
        live_omitted_chars: typed.live.as_ref().and_then(|l| l.omitted_chars),
        artifacts,
    })
}

/// Whether the details (or their `truncation`) report truncated output.
pub fn details_truncated(details: &Value) -> bool {
    let truncated = |value: &Value| {
        serde_json::from_value::<TruncationDetails>(value.clone())
            .ok()
            .and_then(|t| t.truncated)
            .unwrap_or(false)
    };
    truncated(details) || as_record(details).get("truncation").is_some_and(truncated)
}

// --- diffs and matches -------------------------------------------------------

/// `+` and `−` line counts of a unified diff (file headers excluded).
pub fn diff_stats(diff: Option<&str>) -> (usize, usize) {
    let Some(diff) = diff else { return (0, 0) };
    let mut additions = 0;
    let mut deletions = 0;
    for line in diff.split('\n') {
        if line.starts_with('+') && !line.starts_with("+++") {
            additions += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            deletions += 1;
        }
    }
    (additions, deletions)
}

/// A grep match text cut to its first two lines and last line, 260 characters.
pub fn trim_match_text(text: &str) -> String {
    super::paths::trim_text_preview(text, 2, 1, GREP_MATCH_TEXT_MAX).text
}

#[cfg(test)]
#[path = "tests/result.rs"]
mod tests;
