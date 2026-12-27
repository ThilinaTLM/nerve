//! `edit`: exact text replacements, applied all or nothing.

use nerve_compat::json::WholeNumber as _;
use std::path::Path;

use nerve_compat::{text, utf16};
use nerve_contracts::ToolExecutionResult;
use serde_json::{Value, json};

use super::{FileContext, atomic, files, path, text_result};
use crate::ToolError;
use crate::compat_js::PolicyHost;

const MAX_LISTED: usize = 5;
const MAX_SNIPPET: usize = 80;

struct Edit {
    old: String,
    new: String,
}

struct Resolved {
    index: usize,
    start: usize,
    end: usize,
    new: String,
    start_line: usize,
    end_line: usize,
}

/// A failure of the edit with the details the final error adds the operations to.
fn failure(code: &str, message: impl Into<String>, details: Value, retryable: bool) -> ToolError {
    ToolError::coded(code, message, details, retryable)
}

fn argument(message: impl Into<String>, details: Value) -> ToolError {
    failure("EDIT_ARGUMENT_INVALID", message, details, true)
}

fn normalize_endings(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub async fn edit(context: &FileContext, args: &Value) -> Result<ToolExecutionResult, ToolError> {
    let path = path::require(&context.cwd, &args["path"])?;
    let shown = text::trim(args["path"].as_str().unwrap_or_default()).to_owned();
    let outcome = match parse_edits(args) {
        Ok(edits) => {
            let (file, libraries) = (path.clone(), context.libraries.clone());
            context
                .files
                .run(&path, &context.cancel, move || {
                    apply(&file, &shown, &edits, &libraries)
                })
                .await
        }
        Err(error) => Err(error),
    };
    outcome.map_err(|error| with_operations(error, args))
}

/// Every failure reports what happened to each requested edit: none was applied.
fn with_operations(error: ToolError, args: &Value) -> ToolError {
    let ToolError::Failed {
        code,
        message,
        details,
        retryable,
    } = error
    else {
        return error;
    };
    let mut details = match details {
        Some(Value::Object(details)) => details,
        _ => serde_json::Map::new(),
    };
    let failed = ["operationIndex", "index", "currentIndex"]
        .iter()
        .find_map(|key| details.get(*key))
        .and_then(Value::whole_u64);
    let count = args["edits"].as_array().map_or(0, Vec::len);
    let operations: Vec<Value> = (0..count)
        .map(|index| {
            let mut operation = json!({
                "index": index,
                "type": "replace_text",
                "source": "edits",
                "sourceIndex": index,
                "status": "not_applied",
            });
            if failed == Some(index as u64) {
                operation["status"] = "failed".into();
                operation["error"] = message.clone().into();
            }
            operation
        })
        .collect();
    details.insert("appliedCount".to_owned(), 0.into());
    details.insert("operationCount".to_owned(), count.into());
    details.insert("operations".to_owned(), operations.into());
    ToolError::Failed {
        code: Some(code.unwrap_or_else(|| "EDIT_FAILED".to_owned())),
        message,
        details: Some(details.into()),
        retryable,
    }
}

fn parse_edits(args: &Value) -> Result<Vec<Edit>, ToolError> {
    let unexpected = |value: &Value, allowed: [&str; 2]| -> Vec<String> {
        value
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, _)| key.clone())
            .filter(|key| !allowed.contains(&key.as_str()))
            .collect()
    };
    let plural = |list: &[String]| if list.len() == 1 { "" } else { "s" };
    let extra = unexpected(args, ["path", "edits"]);
    if !extra.is_empty() {
        let message = format!(
            "edit received unsupported argument{}: {}. Use only path and edits.",
            plural(&extra),
            extra.join(", ")
        );
        return Err(argument(message, json!({ "unexpected": extra })));
    }
    let edits = args["edits"].as_array().filter(|edits| !edits.is_empty());
    let Some(edits) = edits else {
        let message = "Tool argument 'edits' must contain at least one item.";
        return Err(argument(message, json!({})));
    };
    let parse = |(index, value): (usize, &Value)| {
        let label = format!("edits[{index}]");
        if !value.is_object() {
            let message = format!("{label} must be an object.");
            return Err(argument(message, json!({ "index": index })));
        }
        let extra = unexpected(value, ["oldText", "newText"]);
        if !extra.is_empty() {
            let message = format!(
                "{label} contains unsupported field{}: {}.",
                plural(&extra),
                extra.join(", ")
            );
            return Err(argument(
                message,
                json!({ "index": index, "unexpected": extra }),
            ));
        }
        let Some(old) = value["oldText"].as_str().filter(|old| !old.is_empty()) else {
            let message = format!("{label}.oldText must be a non-empty string.");
            return Err(argument(message, json!({ "index": index })));
        };
        let Some(new) = value["newText"].as_str() else {
            let message = format!("{label}.newText must be a string.");
            return Err(argument(message, json!({ "index": index })));
        };
        let (old, new) = (normalize_endings(old), normalize_endings(new));
        if old == new {
            let message =
                format!("{label}: file already contains this text (oldText equals newText).");
            let details = json!({ "operationIndex": index });
            return Err(failure("EDIT_NO_CHANGE", message, details, false));
        }
        Ok(Edit { old, new })
    };
    edits.iter().enumerate().map(parse).collect()
}

fn apply(
    path: &Path,
    shown: &str,
    edits: &[Edit],
    libraries: &PolicyHost,
) -> Result<ToolExecutionResult, ToolError> {
    let file = path.to_string_lossy().into_owned();
    let refuse =
        |code: &str, message: String| failure(code, message, json!({ "path": file }), false);
    let Some(bytes) = files::read(path)? else {
        let message = format!("file not found: {shown}. Use write to create it.");
        return Err(refuse("EDIT_FILE_NOT_FOUND", message));
    };
    if bytes.contains(&0) {
        let message = format!("{shown} appears to be a binary file.");
        return Err(refuse("EDIT_BINARY_FILE", message));
    }
    // Writing replacement characters back would corrupt a file in another encoding.
    let Ok(raw) = String::from_utf8(bytes) else {
        let message = format!("{shown} is not valid UTF-8; editing it would corrupt it.");
        return Err(refuse("EDIT_BINARY_FILE", message));
    };
    let without_bom = raw.strip_prefix('\u{feff}');
    let bom = without_bom.is_some();
    let body = without_bom.unwrap_or(&raw);
    let crlf = body.matches("\r\n").count();
    let ending = if crlf > body.matches('\n').count() - crlf {
        "\r\n"
    } else {
        "\n"
    };
    let content = normalize_endings(body);

    let mut resolved = Vec::new();
    for (index, edit) in edits.iter().enumerate() {
        resolved.push(resolve(&content, edit, index, &file, shown)?);
    }
    resolved.sort_by_key(|edit| (edit.start, edit.end));
    for pair in resolved.windows(2) {
        let (previous, current) = (&pair[0], &pair[1]);
        if current.start < previous.end {
            let message = format!(
                "edits[{}] overlaps edits[{}] in {shown}. Merge overlapping changes into one edit.",
                current.index, previous.index
            );
            let details = json!({
                "path": file,
                "previousIndex": previous.index,
                "currentIndex": current.index,
            });
            return Err(failure("EDIT_OVERLAP", message, details, true));
        }
    }
    let mut updated = content.clone();
    for edit in resolved.iter().rev() {
        updated.replace_range(edit.start..edit.end, &edit.new);
    }
    if updated == content {
        let message = format!("{shown} already contains this text.");
        let details = json!({ "path": file, "operationCount": edits.len() });
        return Err(failure("EDIT_NO_CHANGE", message, details, false));
    }

    // Derive the details before writing, so that a failure here cannot report a changed
    // file as unchanged.
    let diff = libraries
        .diff(&content, &updated)
        .map_err(|error| ToolError::message(error.to_string()))?;
    let first_changed = first_changed_line(&content, &updated);
    let ranges = describe_ranges(&changed_ranges(&resolved, &updated));
    let mut written = if bom {
        "\u{feff}".to_owned()
    } else {
        String::new()
    };
    if ending == "\n" {
        written.push_str(&updated);
    } else {
        written.push_str(&updated.replace('\n', "\r\n"));
    }
    atomic::write(path, written.as_bytes())?;

    let count = edits.len();
    let plural = if count == 1 { "" } else { "s" };
    let message = format!("Edited {shown}: {count} replacement{plural}, {ranges}.");
    resolved.sort_by_key(|edit| edit.index);
    let operations: Vec<Value> = resolved
        .iter()
        .map(|edit| {
            json!({
                "index": edit.index,
                "status": "applied",
                "type": "replace_text",
                "source": "edits",
                "sourceIndex": edit.index,
                "matchCount": 1,
                "startLine": edit.start_line,
                "endLine": edit.end_line,
                "matchedBy": "unique",
            })
        })
        .collect();
    let mut details = json!({ "diff": diff });
    if let Some(line) = first_changed {
        details["firstChangedLine"] = line.into();
    }
    details["lineEnding"] = ending.into();
    details["bom"] = bom.into();
    details["operationCount"] = count.into();
    details["appliedCount"] = count.into();
    details["operations"] = operations.into();
    details["mutationSummary"] = json!({
        "operation": "edit",
        "outcome": "succeeded",
        "resources": [{ "kind": "file", "path": file }],
        "warnings": [],
    });
    text_result(path, message, Some(details))
}

/// Every offset where `needle` starts, overlapping matches included.
fn match_offsets(content: &str, needle: &str) -> Vec<usize> {
    let step = needle.chars().next().map_or(1, char::len_utf8);
    let mut matches = Vec::new();
    let mut from = 0;
    while let Some(at) = content.get(from..).and_then(|rest| rest.find(needle)) {
        matches.push(from + at);
        from += at + step;
    }
    matches
}

fn line_at(content: &str, offset: usize) -> usize {
    let before = &content.as_bytes()[..offset.min(content.len())];
    1 + before.iter().filter(|byte| **byte == b'\n').count()
}

fn resolve(
    content: &str,
    edit: &Edit,
    index: usize,
    file: &str,
    shown: &str,
) -> Result<Resolved, ToolError> {
    let matches = match_offsets(content, &edit.old);
    let mut details = json!({
        "path": file,
        "operationIndex": index,
        "operationType": "replace_text",
    });
    let Some(&start) = matches.first() else {
        let message = not_found_message(content, &edit.old, index, shown);
        return Err(failure("EDIT_MATCH_NOT_FOUND", message, details, true));
    };
    if matches.len() > 1 {
        details["matchCount"] = matches.len().into();
        let message = ambiguous_message(content, &matches, index);
        return Err(failure("EDIT_MATCH_AMBIGUOUS", message, details, true));
    }
    let end = start + edit.old.len();
    Ok(Resolved {
        index,
        start,
        end,
        new: edit.new.clone(),
        start_line: line_at(content, start),
        end_line: line_at(content, start.max(end - 1)),
    })
}

fn snippet(line: &str) -> String {
    let line = text::trim(line);
    if utf16::len(line) > MAX_SNIPPET {
        format!("{}…", utf16::slice(line, 0, Some(MAX_SNIPPET as i64)))
    } else {
        line.to_owned()
    }
}

fn ambiguous_message(content: &str, matches: &[usize], index: usize) -> String {
    let lines: Vec<&str> = content.split('\n').collect();
    let found: Vec<(usize, String, String, String)> = matches
        .iter()
        .map(|&offset| {
            let number = line_at(content, offset);
            let first = |lines: &mut dyn Iterator<Item = &&str>| {
                lines
                    .map(|line| snippet(line))
                    .find(|text| !text.is_empty())
                    .unwrap_or_default()
            };
            let before = first(&mut lines[..number - 1].iter().rev());
            let after = first(&mut lines[number..].iter());
            (number, snippet(lines[number - 1]), before, after)
        })
        .collect();
    let distinct = |pick: fn(&(usize, String, String, String)) -> &String| {
        found
            .iter()
            .map(pick)
            .collect::<std::collections::HashSet<_>>()
            .len()
    };
    // Prefer the neighbour that differs between matches.
    let use_after = distinct(|m| &m.2) < 2 && distinct(|m| &m.3) > 1;
    let mut message = format!(
        "edits[{index}].oldText matched {} times. Add context that tells them apart:",
        matches.len()
    );
    for (position, (number, line, before, after)) in found.iter().take(MAX_LISTED).enumerate() {
        let after_hint = (!before.is_empty()).then(|| format!("(after: {before})"));
        let before_hint = (!after.is_empty()).then(|| format!("(before: {after})"));
        let hint = if use_after {
            before_hint.or(after_hint)
        } else {
            after_hint.or(before_hint)
        };
        message.push_str(&format!(
            "\n  match {}, line {number}: {line}",
            position + 1
        ));
        if let Some(hint) = hint {
            message.push_str(&format!("  {hint}"));
        }
    }
    if let Some(rest) = found.len().checked_sub(MAX_LISTED).filter(|rest| *rest > 0) {
        message.push_str(&format!("\n  … and {rest} more"));
    }
    message
}

/// Whitespace runs as one space, trimmed, with the original offset of every byte.
fn collapse_whitespace(input: &str) -> (String, Vec<usize>) {
    let (mut collapsed, mut origins) = (String::new(), Vec::new());
    let mut pending = None;
    for (at, c) in input.char_indices() {
        if text::is_whitespace(c) {
            pending = pending.or(Some(at));
            continue;
        }
        if let Some(space) = pending.take()
            && !collapsed.is_empty()
        {
            collapsed.push(' ');
            origins.push(space);
        }
        collapsed.push(c);
        origins.extend(at..at + c.len_utf8());
    }
    (collapsed, origins)
}

fn not_found_message(content: &str, old: &str, index: usize, shown: &str) -> String {
    let base = format!(
        "edits[{index}].oldText was not found in {shown}. Reread the file and use exact current text."
    );
    let (needle, _) = collapse_whitespace(old);
    if needle.is_empty() {
        return base;
    }
    let (haystack, origins) = collapse_whitespace(content);
    let Some(at) = haystack.find(&needle) else {
        return base;
    };
    let number = line_at(content, origins.get(at).copied().unwrap_or(0));
    let line = snippet(content.split('\n').nth(number - 1).unwrap_or_default());
    format!(
        "edits[{index}].oldText was not found in {shown}; only whitespace differs from line {number}: {line}"
    )
}

fn first_changed_line(before: &str, after: &str) -> Option<usize> {
    let (mut before, mut after) = (before.split('\n'), after.split('\n'));
    let mut line = 1;
    loop {
        match (before.next(), after.next()) {
            (None, None) => return None,
            (a, b) if a != b => return Some(line),
            _ => line += 1,
        }
    }
}

/// The line ranges of the replaced regions in the updated content, merged. `resolved` is
/// ordered by position.
fn changed_ranges(resolved: &[Resolved], updated: &str) -> Vec<(usize, usize)> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut shift: isize = 0;
    for edit in resolved {
        let start = edit.start.saturating_add_signed(shift);
        shift += edit.new.len() as isize - (edit.end - edit.start) as isize;
        let last_byte = start.max((start + edit.new.len()).saturating_sub(1));
        let range = (line_at(updated, start), line_at(updated, last_byte));
        match ranges.last_mut() {
            Some(last) if range.0 <= last.1 => last.1 = last.1.max(range.1),
            _ => ranges.push(range),
        }
    }
    ranges
}

fn describe_ranges(ranges: &[(usize, usize)]) -> String {
    let mut parts: Vec<String> = ranges
        .iter()
        .take(MAX_LISTED)
        .map(|&(start, end)| {
            if start == end {
                start.to_string()
            } else {
                format!("{start}-{end}")
            }
        })
        .collect();
    let single = ranges.len() == 1 && ranges[0].0 == ranges[0].1;
    let noun = if single { "line" } else { "lines" };
    let rest = ranges.len() - parts.len();
    if rest > 0 {
        return format!("{noun} {} and {rest} more", parts.join(", "));
    }
    let last = parts.pop().unwrap_or_default();
    if parts.is_empty() {
        format!("{noun} {last}")
    } else {
        format!("{noun} {} and {last}", parts.join(", "))
    }
}
