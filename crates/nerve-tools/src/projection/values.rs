//! Reading a tool result the way the TypeScript code reads it: any field may be absent or
//! of another type.

use nerve_compat::{json, number};
use nerve_contracts::{
    ExactContinuation, ExactContinuationCursorDirection, ExactContinuationCursorValue,
    ProjectionCount, ProjectionCountKind, ToolArtifactAccess, ToolArtifactRole,
    ValidatedToolArtifact, ValidatedToolArtifactAvailability,
};
use serde_json::{Map, Value};

use super::Block;

/// `value[key]`, or `undefined` when `value` is not an object.
pub fn get<'a>(value: &'a Value, key: &str) -> &'a Value {
    value
        .as_object()
        .and_then(|map| map.get(key))
        .unwrap_or(&Value::Null)
}

pub fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite())
}

pub fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

pub fn first_number(values: &[&Value]) -> Option<f64> {
    values.iter().find_map(|value| number(value))
}

pub fn first_string<'a>(values: &[&'a Value]) -> Option<&'a str> {
    values
        .iter()
        .find_map(|value| value.as_str().filter(|text| !text.is_empty()))
}

/// JavaScript truthiness.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `String(value)`.
pub fn js_string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => number::to_js_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(values) => values
            .iter()
            .map(|v| {
                if v.is_null() {
                    String::new()
                } else {
                    js_string(v)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

pub fn js_number(value: f64) -> String {
    number::to_js_string(value)
}

/// The record's values of `keys` that are present and not null, in the order of `keys`.
pub fn pick(value: &Map<String, Value>, keys: &[&str]) -> Vec<(String, Value)> {
    keys.iter()
        .filter_map(|key| {
            value
                .get(*key)
                .filter(|v| !v.is_null())
                .map(|v| ((*key).to_owned(), v.clone()))
        })
        .collect()
}

/// `key: value` per line.
pub fn format_flat(entries: &[(String, Value)]) -> String {
    entries
        .iter()
        .map(|(key, value)| {
            let shown = match value {
                Value::Array(values) => values.iter().map(js_string).collect::<Vec<_>>().join(", "),
                other => js_string(other),
            };
            format!("{key}: {shown}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text of a result that has no better form.
pub fn fallback_text(value: &Value) -> String {
    if let Value::String(text) = value {
        return text.clone();
    }
    if let Value::Object(record) = value {
        if let Some(content) = record.get("content").and_then(Value::as_str) {
            return content.to_owned();
        }
        let mut output = Vec::new();
        for stream in ["stdout", "stderr"] {
            if let Some(text) = record.get(stream).and_then(Value::as_str)
                && !text.is_empty()
            {
                output.push(format!("{stream}:\n{text}"));
            }
        }
        if let Some(code) = record.get("exitCode") {
            output.push(format!("exitCode: {}", js_string(code)));
        }
        if !output.is_empty() {
            return output.join("\n\n");
        }
    }
    let redacted = redact_images(value);
    json::stringify_pretty(&redacted).unwrap_or_else(|_| js_string(value))
}

fn redact_images(value: &Value) -> Value {
    match value {
        Value::Array(values) => values.iter().map(redact_images).collect(),
        Value::Object(record) => {
            let image = record.get("type").and_then(Value::as_str) == Some("image");
            Value::Object(
                record
                    .iter()
                    .map(|(key, nested)| {
                        let nested = if key == "data" && image {
                            Value::from("[image data omitted]")
                        } else {
                            redact_images(nested)
                        };
                        (key.clone(), nested)
                    })
                    .collect(),
            )
        }
        other => other.clone(),
    }
}

/// `result.contentBlocks` when every one is a text or image block.
pub fn content_blocks(result: &Value) -> Option<Vec<Block>> {
    let raw = get(result, "contentBlocks").as_array()?;
    if raw.is_empty() {
        return None;
    }
    raw.iter()
        .map(|block| {
            let field = |name| get(block, name).as_str().map(str::to_owned);
            match get(block, "type").as_str()? {
                "text" => Some(Block::Text {
                    text: field("text")?,
                }),
                "image" => Some(Block::Image {
                    data: field("data")?,
                    mime_type: field("mimeType")?,
                }),
                _ => None,
            }
        })
        .collect()
}

pub fn joined_text(blocks: &[Block]) -> String {
    blocks
        .iter()
        .filter_map(Block::as_text)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn count(kind: ProjectionCountKind, original: f64, displayed: usize) -> ProjectionCount {
    let original = original.max(0.0) as u64;
    let displayed = displayed as u64;
    ProjectionCount {
        kind,
        original,
        displayed,
        omitted: original.saturating_sub(displayed),
    }
}

pub fn available(artifact: &ValidatedToolArtifact) -> bool {
    artifact.availability == ValidatedToolArtifactAvailability::Available
}

/// Available artifacts that hold the whole result or what was cut from it.
pub fn recovers(artifact: &ValidatedToolArtifact) -> bool {
    available(artifact)
        && matches!(
            artifact.role,
            ToolArtifactRole::PrimaryResult | ToolArtifactRole::OverflowRecovery
        )
}

pub fn agent_path(artifact: &ValidatedToolArtifact) -> Option<&str> {
    match &artifact.access {
        ToolArtifactAccess::AgentFile { path } => Some(path),
        _ => None,
    }
}

/// `Fetched content (3120 lines) saved to /p/a.md; read or grep it.`
pub fn saved_file_notice(label: &str, path: &str, lines: Option<u64>, tools: &[String]) -> String {
    let lines = lines.map(|n| format!(" ({n} lines)")).unwrap_or_default();
    let tools = if tools.is_empty() {
        String::new()
    } else {
        format!("; {} it", tools.join(" or "))
    };
    format!("{label}{lines} saved to {path}{tools}.")
}

pub fn tool_names(artifact: &ValidatedToolArtifact) -> Vec<String> {
    artifact
        .recommended_tools
        .iter()
        .filter_map(|tool| {
            serde_json::to_value(tool)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
        })
        .collect()
}

pub fn artifact_notice_lines(
    artifacts: &[ValidatedToolArtifact],
    role: ToolArtifactRole,
) -> Vec<String> {
    artifacts
        .iter()
        .filter(|a| available(a) && a.role == role)
        .filter_map(|a| match &a.access {
            ToolArtifactAccess::AgentFile { path } => Some(saved_file_notice(
                &a.label,
                path,
                a.size.lines,
                &tool_names(a),
            )),
            ToolArtifactAccess::MetadataOnly {
                location: Some(location),
            } if role == ToolArtifactRole::PrimaryResult && !location.is_empty() => {
                Some(format!("{}: {location} (metadata only)", a.label))
            }
            _ => None,
        })
        .collect()
}

/// The paging hints a result's details name.
pub fn continuations(details: &Value) -> Vec<ExactContinuation> {
    let either = |a: &str, b: &str| match get(details, a) {
        Value::Null => get(details, b),
        value => value,
    };
    let cursor = |name: &str, value, direction| ExactContinuation::Cursor {
        cursor_name: name.to_owned(),
        value,
        direction,
    };
    let mut output = Vec::new();
    if let Some(next) = either("nextPageToken", "next_page_token").as_str() {
        output.push(ExactContinuation::PageToken {
            parameter: "nextPageToken".to_owned(),
            value: next.to_owned(),
        });
    }
    let next = match either("nextCursor", "cursor") {
        Value::String(s) => Some(ExactContinuationCursorValue::Variant0(s.clone())),
        value => value.as_f64().map(ExactContinuationCursorValue::Variant1),
    };
    if let Some(next) = next {
        output.push(cursor(
            "cursor",
            next,
            ExactContinuationCursorDirection::After,
        ));
    }
    if let Some(older) = first_number(&[get(details, "olderBeforeSeq"), get(details, "beforeSeq")])
    {
        output.push(cursor(
            "cursor",
            ExactContinuationCursorValue::Variant1(older),
            ExactContinuationCursorDirection::Before,
        ));
    }
    if let Some(future) =
        first_number(&[get(details, "futureSinceSeq"), get(details, "nextCursor")])
    {
        output.push(cursor(
            "sinceSeq",
            ExactContinuationCursorValue::Variant1(future),
            ExactContinuationCursorDirection::After,
        ));
    }
    output
}

/// One copyable hint: `Next: {"offset":95}`; a backward cursor reads `Earlier:`.
pub fn continuation_text(continuation: &ExactContinuation) -> String {
    let hint = |label: &str, name: &str, value: String| {
        format!("{label}: {{{}:{value}}}", json::quote(name))
    };
    match continuation {
        ExactContinuation::Line { next_offset, .. } => {
            hint("Next", "offset", next_offset.to_string())
        }
        ExactContinuation::Byte {
            next_byte_offset, ..
        } => hint("Next", "byteOffset", next_byte_offset.to_string()),
        ExactContinuation::Cursor {
            cursor_name,
            value,
            direction,
        } => {
            let label = match direction {
                ExactContinuationCursorDirection::Before => "Earlier",
                ExactContinuationCursorDirection::After => "Next",
            };
            let value = match value {
                ExactContinuationCursorValue::Variant0(s) => json::quote(s),
                ExactContinuationCursorValue::Variant1(n) => js_number(*n),
            };
            hint(label, cursor_name, value)
        }
        ExactContinuation::PageToken { parameter, value } => {
            hint("Next", parameter, json::quote(value))
        }
    }
}
