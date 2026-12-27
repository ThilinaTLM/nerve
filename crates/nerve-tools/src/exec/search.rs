//! `grep` and `find`, over the ignore-aware search of `nerve-files`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nerve_compat::json::quote;
use nerve_compat::{text, utf16};
use nerve_contracts::ToolExecutionResult;
use nerve_files::files::{FindOptions, GrepLine, GrepOptions, SearchError};
use serde_json::{Value, json};

use super::{FileContext, cut_details, from_json, number, path};
use crate::ToolError;
use crate::output::{BoundedText, FILE_OUTPUT_MAX_LINE_CHARS, MAX_SAFE_INTEGER, bound_text};

const TIMEOUT: Duration = Duration::from_secs(30);
/// Longest line `grep` shows, in UTF-16 units.
const GREP_LINE_CHARS: usize = 500;
/// A longer file gets no `read` hint for its cut lines.
const HINT_FILE_BYTES: u64 = 64 * 1024 * 1024;

fn search_error(error: SearchError, tool: &str) -> ToolError {
    match error {
        SearchError::Cancelled => ToolError::Cancelled {
            message: format!("{tool} execution aborted."),
        },
        SearchError::Timeout(_) => {
            ToolError::message(format!("{tool} timed out after {}ms.", TIMEOUT.as_millis()))
        }
        SearchError::InvalidPattern {
            description,
            column,
        } => {
            let column = column.map(|c| format!(" (column {c})")).unwrap_or_default();
            ToolError::message(format!("Invalid {tool} pattern: {description}{column}."))
        }
        SearchError::Failed(message) => ToolError::message(message),
    }
}

/// `stat` of a search path, with the listing that helps correct a wrong one.
pub(super) fn stat(input: &Value, resolved: &Path) -> Result<std::fs::Metadata, ToolError> {
    std::fs::metadata(resolved).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            ToolError::message(path::not_found_message(input, resolved, true))
        } else {
            super::files::failed(&error, "stat", Some(resolved))
        }
    })
}

pub(super) fn not_a_directory(input: &Value, resolved: &Path, is_file: bool) -> ToolError {
    let label = match input.as_str() {
        Some(input) => text::trim(input).to_owned(),
        None => resolved.to_string_lossy().into_owned(),
    };
    ToolError::message(if is_file {
        format!("not a directory: {label} is a file. Use read.")
    } else {
        format!("not a directory: {label}")
    })
}

/// The `path` of `find` and `ls`: the working directory when absent or blank.
pub(super) fn directory_argument(args: &Value) -> Value {
    match &args["path"] {
        Value::Null => ".".into(),
        Value::String(path) if text::trim(path).is_empty() => ".".into(),
        other => other.clone(),
    }
}

struct Scope {
    roots: Vec<PathBuf>,
    /// The directory result paths are relative to.
    display_root: PathBuf,
}

fn scope(cwd: &Path, args: &Value) -> Result<Scope, ToolError> {
    let (single, many) = (args.get("path"), args.get("paths"));
    if single.is_some() && many.is_some() {
        return Err(ToolError::message(
            "grep accepts either 'path' or 'paths', not both.",
        ));
    }
    let not_paths = || ToolError::message("grep 'paths' must be a non-empty array of strings.");
    let inputs: Vec<String> = match (many, single) {
        (Some(many), _) => {
            let many = many.as_array().filter(|list| !list.is_empty());
            many.ok_or_else(not_paths)?
                .iter()
                .map(|input| {
                    input
                        .as_str()
                        .filter(|input| !text::trim(input).is_empty())
                        .map(str::to_owned)
                        .ok_or_else(not_paths)
                })
                .collect::<Result<_, _>>()?
        }
        (None, Some(path)) => {
            let path = path
                .as_str()
                .ok_or_else(|| ToolError::message("grep 'path' must be a string."))?;
            let path = if text::trim(path).is_empty() {
                "."
            } else {
                path
            };
            vec![path.to_owned()]
        }
        (None, None) => vec![".".to_owned()],
    };
    let mut roots = Vec::new();
    let mut bases = Vec::new();
    for input in inputs {
        let resolved = path::resolve_tool_path(cwd, &input);
        let info = stat(&input.as_str().into(), &resolved)?;
        if !info.is_file() && !info.is_dir() {
            return Err(ToolError::message(format!(
                "grep path is not a file or directory: {} (resolved to {}).",
                quote(&input),
                resolved.display()
            )));
        }
        let base = if info.is_dir() {
            resolved.as_path()
        } else {
            resolved.parent().unwrap_or(&resolved)
        };
        bases.push(base.to_path_buf());
        roots.push(resolved);
    }
    let display_root = common_ancestor(&bases);
    Ok(Scope {
        roots,
        display_root,
    })
}

fn common_ancestor(paths: &[PathBuf]) -> PathBuf {
    let mut current = paths.first().cloned().unwrap_or_default();
    for path in paths.iter().skip(1) {
        while !path.starts_with(&current) {
            if !current.pop() {
                break;
            }
        }
    }
    current
}

fn bound_line(line: &str) -> BoundedText {
    bound_text(line, FILE_OUTPUT_MAX_LINE_CHARS, 1, GREP_LINE_CHARS)
}

/// A copyable `read` call for the part of a cut line that `grep` did not show.
fn read_hint(cwd: &Path, display_root: &Path, cut: &GrepLine) -> Option<String> {
    let absolute = path::resolve(display_root, &cut.path);
    if std::fs::metadata(&absolute).ok()?.len() > HINT_FILE_BYTES {
        return None;
    }
    let bytes = std::fs::read(&absolute).ok()?;
    let start = match cut.line {
        1 => 0,
        line => {
            let skipped = usize::try_from(line - 2).ok()?;
            let newlines = bytes.iter().enumerate().filter(|(_, b)| **b == b'\n');
            newlines.map(|(at, _)| at + 1).nth(skipped)?
        }
    };
    let shown = utf16::slice(&cut.text, 0, Some(GREP_LINE_CHARS as i64)).len();
    let shown_path = match absolute.strip_prefix(cwd) {
        Ok(inside) if !inside.as_os_str().is_empty() => inside
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/"),
        _ => absolute.to_string_lossy().into_owned(),
    };
    Some(format!(
        "{{\"path\":{},\"byteOffset\":{}}}",
        quote(&shown_path),
        start + shown
    ))
}

pub async fn grep(context: &FileContext, args: &Value) -> Result<ToolExecutionResult, ToolError> {
    let Some(pattern) = args["pattern"].as_str().filter(|p| !p.is_empty()) else {
        return Err(ToolError::message(
            "Tool argument 'pattern' must be a non-empty string.",
        ));
    };
    let scope = scope(&context.cwd, args)?;
    let limit = number(&args["limit"], 100).min(2000);
    let options = GrepOptions {
        pattern: pattern.to_owned(),
        literal: args["literal"] == true,
        ignore_case: args["ignoreCase"] == true,
        glob: args["glob"].as_str().map(str::to_owned),
        context: number(&args["context"], 0),
        limit,
        max_line_bytes: Some(FILE_OUTPUT_MAX_LINE_CHARS),
        timeout: Some(TIMEOUT),
    };
    let found = nerve_files::files::grep(
        scope.display_root.clone(),
        scope.roots,
        options,
        &context.cancel,
    )
    .await
    .map_err(|error| search_error(error, "grep"))?;

    let mut truncated_lines = 0;
    let mut first_cut = None;
    let mut texts = Vec::with_capacity(found.lines.len());
    let mut match_texts = HashMap::new();
    for line in &found.lines {
        let bounded = bound_line(&line.text);
        if bounded.truncated {
            truncated_lines += 1;
            first_cut.get_or_insert(line);
        }
        if line.is_match {
            match_texts.insert((line.path.as_str(), line.line), bounded.text.clone());
        }
        texts.push(bounded.text);
    }
    let matches: Vec<Value> = found
        .lines
        .iter()
        .filter(|line| line.is_match)
        .map(|line| {
            let text = match_texts.get(&(line.path.as_str(), line.line));
            json!({ "path": line.path, "line": line.line, "text": text })
        })
        .collect();
    let hint = first_cut.and_then(|cut| read_hint(&context.cwd, &scope.display_root, cut));

    let mut output = Vec::new();
    let mut previous: Option<&GrepLine> = None;
    for (line, text) in found.lines.iter().zip(&texts) {
        if previous.is_some_and(|p| p.path != line.path || p.line + 1 != line.line) {
            output.push("--".to_owned());
        }
        let mark = if line.is_match { ':' } else { '-' };
        output.push(format!("{}{mark}{}{mark} {text}", line.path, line.line));
        previous = Some(line);
    }
    if matches.is_empty() {
        output.push("No matches found.".to_owned());
    }
    if found.total_matches > matches.len() as u64 {
        output.push(String::new());
        output.push(format!(
            "Showing {} of {} matches. Narrow with path, glob or a tighter pattern.",
            matches.len(),
            found.total_matches
        ));
    }
    if truncated_lines > 0 {
        let plural = if truncated_lines == 1 { "" } else { "s" };
        let next = hint
            .map(|hint| format!(" Next: read {hint}"))
            .unwrap_or_default();
        output.push(String::new());
        output.push(format!(
            "{truncated_lines} line{plural} cut to {GREP_LINE_CHARS} chars.{next}"
        ));
    }
    let bounded = bound_text(
        &output.join("\n"),
        0,
        MAX_SAFE_INTEGER,
        FILE_OUTPUT_MAX_LINE_CHARS,
    );

    let mut details = json!({
        "totalMatches": found.total_matches,
        "totalFiles": found.total_files,
        "returnedMatches": matches.len(),
        "producerLimitReached": matches.len() >= limit,
    });
    if bounded.truncated || truncated_lines > 0 {
        let (boundary, mut snapshot) = cut_details(&bounded)?;
        snapshot["truncated"] = true.into();
        snapshot["truncatedLines"] = truncated_lines.into();
        details["truncation"] = boundary;
        details["truncatedLines"] = truncated_lines.into();
        details["outputLimits"] = json!({ "execution": snapshot });
    }
    from_json(json!({
        "path": scope.display_root.to_string_lossy(),
        "matches": matches,
        "content": bounded.text,
        "contentBlocks": [{ "type": "text", "text": bounded.text }],
        "details": details,
    }))
}

pub async fn find(context: &FileContext, args: &Value) -> Result<ToolExecutionResult, ToolError> {
    let Some(pattern) = args["pattern"].as_str().filter(|p| !p.is_empty()) else {
        return Err(ToolError::message(
            "Tool argument 'pattern' must be a non-empty string.",
        ));
    };
    let input = directory_argument(args);
    let root = path::require(&context.cwd, &input)?;
    let info = stat(&input, &root)?;
    if !info.is_dir() {
        return Err(not_a_directory(&input, &root, info.is_file()));
    }
    let limit = number(&args["limit"], 1000).min(5000);
    let options = FindOptions {
        pattern: pattern.to_owned(),
        limit,
        timeout: Some(TIMEOUT),
    };
    let found = nerve_files::files::find_files(root.clone(), options, &context.cancel)
        .await
        .map_err(|error| search_error(error, "find"))?;
    let entries: Vec<Value> = found
        .paths
        .iter()
        .map(|path| json!({ "path": path, "kind": "file" }))
        .collect();
    let mut lines: Vec<String> = found.paths.iter().take(limit).cloned().collect();
    if lines.is_empty() {
        lines.push("No files found.".to_owned());
    }
    if found.total > lines.len() as u64 && !found.paths.is_empty() {
        let shown = lines.len();
        lines.push(String::new());
        lines.push(format!(
            "Showing {shown} of {} files. Narrow with path or a tighter pattern.",
            found.total
        ));
    }
    let bounded = bound_text(
        &lines.join("\n"),
        0,
        MAX_SAFE_INTEGER,
        FILE_OUTPUT_MAX_LINE_CHARS,
    );
    let mut details = json!({
        "totalEntries": found.total,
        "returnedEntries": entries.len(),
        "producerLimitReached": found.total >= limit as u64,
    });
    if bounded.truncated {
        let (boundary, snapshot) = cut_details(&bounded)?;
        details["truncation"] = boundary;
        details["outputLimits"] = json!({ "execution": snapshot });
    }
    from_json(json!({
        "path": root.to_string_lossy(),
        "entries": entries,
        "content": bounded.text,
        "contentBlocks": [{ "type": "text", "text": bounded.text }],
        "details": details,
    }))
}
