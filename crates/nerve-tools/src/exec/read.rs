use std::path::Path;

use nerve_compat::utf16;
use nerve_contracts::ToolExecutionResult;
use serde_json::{Map, Value, json};

use super::{FileContext, files, from_json, path, text_result};
use crate::ToolError;
use crate::output::{
    BoundedText, DEFAULT_MAX_BYTES, DEFAULT_MAX_LINES, FILE_OUTPUT_MAX_LINE_CHARS, bound_text,
    count_lines,
};

const READ_BYTE_LIMIT: usize = FILE_OUTPUT_MAX_LINE_CHARS;
const READ_LINE_MAX_LIMIT: usize = 5000;
/// `Number.MAX_SAFE_INTEGER`, which the recorded limit shows.
const MAX_SAFE_INTEGER: usize = (1 << 53) - 1;

fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png")
    } else if bytes.starts_with(b"GIF") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

/// A non-negative whole number argument.
fn number(value: &Value, fallback: usize) -> usize {
    value
        .as_f64()
        .filter(|n| n.is_finite())
        .map_or(fallback, |n| n.max(0.0).floor() as usize)
}

pub async fn read(context: &FileContext, args: &Value) -> Result<ToolExecutionResult, ToolError> {
    let (cwd, args) = (context.cwd.clone(), args.clone());
    if context.cancel.is_cancelled() {
        return Err(ToolError::cancelled());
    }
    tokio::task::spawn_blocking(move || read_blocking(&cwd, &args))
        .await
        .unwrap_or_else(|error| Err(ToolError::message(error.to_string())))
}

fn read_blocking(cwd: &Path, args: &Value) -> Result<ToolExecutionResult, ToolError> {
    let path = path::resolve_read_path(cwd, &args["path"])?;
    let Some(bytes) = files::read(&path)? else {
        let message = path::not_found_message(&args["path"], &path, true);
        return Err(ToolError::message(message));
    };
    let byte_range = args["byteOffset"].is_number() || args["byteLimit"].is_number();
    if byte_range && (args["limit"].is_number() || args["offset"].is_number()) {
        return Err(ToolError::message(
            "Use either line arguments ('offset'/'limit') or byte arguments ('byteOffset'/'byteLimit'), not both.",
        ));
    }
    if let Some(mime) = image_type(&bytes).filter(|_| !byte_range) {
        let content = format!("Read image file [{mime}]");
        return from_json(json!({
            "path": path.to_string_lossy(),
            "content": content,
            "contentBlocks": [
                { "type": "text", "text": content },
                { "type": "image", "data": nerve_compat::base64::encode(&bytes), "mimeType": mime },
            ],
        }));
    }
    if byte_range {
        return read_bytes(&path, &bytes, args);
    }
    read_lines(&path, &nerve_compat::text::decode_utf8(&bytes), args)
}

/// A JSON object without the absent values.
fn object<const N: usize>(entries: [(&str, Option<Value>); N]) -> Value {
    let entries = entries
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_owned(), value?)));
    Value::Object(entries.collect::<Map<_, _>>())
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

fn read_lines(path: &Path, content: &str, args: &Value) -> Result<ToolExecutionResult, ToolError> {
    let ends_with_newline = content.ends_with('\n');
    let mut lines: Vec<&str> = if content.is_empty() {
        Vec::new()
    } else {
        content.split('\n').collect()
    };
    // `split(/\r?\n/)`: a `\r` belongs to the separator only before a `\n`.
    let last = lines.len().saturating_sub(1);
    for line in &mut lines[..last] {
        *line = line.strip_suffix('\r').unwrap_or(line);
    }
    if ends_with_newline {
        lines.pop();
    }
    let total = lines.len();
    let offset = number(&args["offset"], 1);
    let requested = number(&args["limit"], DEFAULT_MAX_LINES);
    let limit = requested.min(READ_LINE_MAX_LIMIT);
    let start = offset.saturating_sub(1);
    let from = start.min(total);
    let selected = &lines[from..from.saturating_add(limit).min(total)];
    let remaining = total.saturating_sub(start.saturating_add(limit));
    let bounded = bound_text(
        &selected.join("\n"),
        DEFAULT_MAX_BYTES,
        limit,
        FILE_OUTPUT_MAX_LINE_CHARS,
    );
    let byte_cut = bounded.omitted_lines > 0 || bounded.partial_line;
    let returned = if byte_cut {
        count_lines(&bounded.text)
    } else {
        selected.len()
    };
    // The line after the last complete one; a cut line is read again from its start.
    let next = (offset + returned).saturating_sub(usize::from(bounded.partial_line));
    let has_more = next <= total;
    let explicit_limit = args["limit"].is_number();
    let clamped = explicit_limit && requested > READ_LINE_MAX_LIMIT && remaining > 0;
    let tool_cut = byte_cut || (remaining > 0 && (!explicit_limit || clamped));
    let long_line = (bounded.truncated_lines > 0)
        .then(|| first_long_line(content, &selected[..returned.min(selected.len())], start))
        .flatten();

    let mut parts = vec![bounded.text.clone()];
    if !(offset == 1 && !has_more) {
        if returned == 0 {
            parts.push(format!("No lines at offset {offset}; file has {total}."));
        } else {
            // `offset` 0 counts like 1 for the slice but not for these numbers.
            let end = (offset + returned) as i64 - 1;
            let mut trailer = vec![format!("Lines {offset}-{end} of {total}")];
            if clamped {
                trailer.push(format!("limit clamped to {READ_LINE_MAX_LIMIT}"));
            }
            if tool_cut && has_more {
                trailer.push(format!("Next: {{\"offset\":{next}}}"));
            }
            parts.push(trailer.join(". "));
        }
    }
    if let Some((line, byte_offset)) = long_line {
        parts.push(format!(
            "Line {line} cut at {FILE_OUTPUT_MAX_LINE_CHARS} chars. Rest: {{\"byteOffset\":{byte_offset}}}"
        ));
    }
    parts.retain(|part| !part.is_empty());

    let next_offset = has_more.then_some(next);
    let returned_end = (offset + returned) as i64 - 1;
    let range = object([
        ("mode", Some("lines".into())),
        ("requestedStartLine", Some(offset.into())),
        ("requestedLimit", Some(limit.into())),
        ("sourceTotalLines", Some(total.into())),
        ("returnedStartLine", Some(offset.into())),
        ("returnedEndLine", Some(returned_end.into())),
        ("returnedContentLines", Some(returned.into())),
        ("sourceEndsWithNewline", Some(ends_with_newline.into())),
        ("nextOffset", next_offset.map(Value::from)),
    ]);
    let mut details = json!({ "range": range });
    if bounded.truncated || remaining > 0 {
        let (mut boundary, mut snapshot) = cut_details(&bounded)?;
        let omitted = bounded.omitted_lines + remaining;
        for value in [&mut boundary, &mut snapshot] {
            value["truncated"] = true.into();
            value["omittedLines"] = omitted.into();
        }
        if let Some(next) = next_offset {
            boundary["nextOffset"] = next.into();
        }
        details["truncation"] = boundary;
        details["outputLimits"] = object([
            ("execution", Some(snapshot)),
            (
                "continuation",
                next_offset.map(|n| json!({ "nextOffset": n })),
            ),
        ]);
    }
    text_result(path, parts.join("\n\n"), Some(details))
}

/// The first shortened line shown, with the byte offset where its cut-off rest starts.
fn first_long_line(content: &str, shown: &[&str], start: usize) -> Option<(usize, usize)> {
    let index = shown
        .iter()
        .position(|line| utf16::len(line) > FILE_OUTPUT_MAX_LINE_CHARS)?;
    let skipped = start + index;
    let position = match skipped {
        0 => 0,
        _ => content.match_indices('\n').nth(skipped - 1)?.0 + 1,
    };
    let kept = utf16::slice(shown[index], 0, Some(FILE_OUTPUT_MAX_LINE_CHARS as i64));
    Some((skipped + 1, position + kept.len()))
}

fn read_bytes(path: &Path, bytes: &[u8], args: &Value) -> Result<ToolExecutionResult, ToolError> {
    let offset = number(&args["byteOffset"], 0).min(bytes.len());
    let model_limit = number(&args["byteLimit"], 0);
    let limit = match model_limit {
        0 => READ_BYTE_LIMIT,
        limit => limit.min(READ_BYTE_LIMIT),
    };
    let requested_end = bytes.len().min(offset + limit);
    // Keep characters whole: skip into the next one at the start, drop a cut one at the end.
    let continues = |at: usize| bytes.get(at).is_some_and(|byte| byte & 0xc0 == 0x80);
    let (mut start, mut end) = (offset, requested_end);
    while start < end && continues(start) {
        start += 1;
    }
    while end > start && continues(end) {
        end -= 1;
    }
    let text = nerve_compat::text::decode_utf8(&bytes[start..end]);
    let bounded = bound_text(&text, limit, MAX_SAFE_INTEGER, limit);
    let next = (end < bytes.len()).then_some(end);
    let clamped = model_limit > READ_BYTE_LIMIT && next.is_some();
    // Only a cut the tool imposed (default or capped limit) gets a `Next` hint.
    let tool_cut = model_limit == 0 || clamped;
    let trailer = if end == start {
        (!bytes.is_empty())
            .then(|| format!("No bytes at byteOffset {offset}; file has {}.", bytes.len()))
    } else if start == 0 && next.is_none() {
        None
    } else {
        let mut parts = vec![format!("Bytes {start}-{} of {}", end - 1, bytes.len())];
        if clamped {
            parts.push(format!("byteLimit clamped to {READ_BYTE_LIMIT}"));
        }
        if let Some(next) = next.filter(|_| tool_cut) {
            parts.push(format!("Next: {{\"byteOffset\":{next}}}"));
        }
        Some(parts.join(". "))
    };
    let output: Vec<&str> = [Some(bounded.text.as_str()), trailer.as_deref()]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    let (boundary, snapshot) = cut_details(&bounded)?;
    let range = object([
        ("mode", Some("bytes".into())),
        ("requestedByteOffset", Some(offset.into())),
        ("requestedByteLimit", Some(limit.into())),
        ("sourceBytes", Some(bytes.len().into())),
        ("returnedByteStart", Some(offset.into())),
        ("returnedByteEnd", Some(requested_end.into())),
        ("utf8AdjustedStart", Some(start.into())),
        ("utf8AdjustedEnd", Some(end.into())),
        ("nextByteOffset", next.map(Value::from)),
    ]);
    let details = object([
        ("byteOffset", Some(offset.into())),
        ("range", Some(range)),
        ("byteLimit", Some(limit.into())),
        ("actualByteOffset", Some(start.into())),
        ("actualByteEnd", Some(end.into())),
        ("size", Some(bytes.len().into())),
        ("nextByteOffset", next.map(Value::from)),
        ("truncation", bounded.truncated.then_some(boundary)),
        (
            "outputLimits",
            Some(object([
                ("execution", Some(snapshot)),
                ("continuation", next.map(|n| json!({ "nextByteOffset": n }))),
            ])),
        ),
    ]);
    text_result(path, output.join("\n\n"), Some(details))
}
