use std::path::Path;

use nerve_compat::order::locale_compare;
use nerve_compat::text::to_lower_case;
use nerve_contracts::ToolExecutionResult;
use serde_json::{Value, json};

use super::search::{directory_argument, not_a_directory, stat};
use super::{FileContext, cut_details, files, from_json, number, path};
use crate::ToolError;
use crate::output::{FILE_OUTPUT_MAX_LINE_CHARS, MAX_SAFE_INTEGER, bound_text};

pub async fn ls(context: &FileContext, args: &Value) -> Result<ToolExecutionResult, ToolError> {
    let (cwd, args) = (context.cwd.clone(), args.clone());
    if context.cancel.is_cancelled() {
        return Err(ToolError::cancelled());
    }
    tokio::task::spawn_blocking(move || list(&cwd, &args))
        .await
        .unwrap_or_else(|error| Err(ToolError::message(error.to_string())))
}

fn list(cwd: &Path, args: &Value) -> Result<ToolExecutionResult, ToolError> {
    let input = directory_argument(args);
    let root = path::require(cwd, &input)?;
    let info = stat(&input, &root)?;
    if !info.is_dir() {
        return Err(not_a_directory(&input, &root, info.is_file()));
    }
    let limit = number(&args["limit"], 500).min(5000);
    let failed = |error| files::failed(&error, "scandir", Some(&root));
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&root).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // The type of the entry itself: a link is neither a file nor a directory.
        let kind = entry.file_type().map_err(failed)?;
        let kind = if kind.is_dir() {
            "directory"
        } else if kind.is_file() {
            "file"
        } else {
            "other"
        };
        found.push((to_lower_case(&name), name, kind));
    }
    found.sort_by(|a, b| locale_compare(&a.0, &b.0));
    let total = found.len();
    let entries: Vec<(String, &str)> = found
        .into_iter()
        .take(limit)
        .map(|(_, name, kind)| {
            let suffix = if kind == "directory" { "/" } else { "" };
            (format!("{name}{suffix}"), kind)
        })
        .collect();
    let mut content = entries
        .iter()
        .map(|(path, _)| path.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if total > entries.len() {
        if !content.is_empty() {
            content.push_str("\n\n");
        }
        content.push_str(&format!(
            "Showing {} of {total} entries. List a subdirectory or use find with a pattern.",
            entries.len()
        ));
    }
    let bounded = bound_text(&content, 0, MAX_SAFE_INTEGER, FILE_OUTPUT_MAX_LINE_CHARS);
    let mut details = json!({
        "totalEntries": total,
        "returnedEntries": entries.len(),
        "producerLimitReached": total > entries.len(),
    });
    if bounded.truncated {
        let (boundary, snapshot) = cut_details(&bounded)?;
        details["truncation"] = boundary;
        details["outputLimits"] = json!({ "execution": snapshot });
    }
    let entries: Vec<Value> = entries
        .iter()
        .map(|(path, kind)| json!({ "path": path, "kind": kind }))
        .collect();
    from_json(json!({
        "path": root.to_string_lossy(),
        "entries": entries,
        "content": bounded.text,
        "contentBlocks": [{ "type": "text", "text": bounded.text }],
        "details": details,
    }))
}
