//! What a quick_script card shows, as data: the port of
//! `tools/views/quick-script-calls.ts` and the derivations of
//! `QuickScriptToolView.svelte` (which calls show, planned operations,
//! artifacts named in call summaries, the output or failure text).

use serde_json::Value;

use super::chips::operation_lines;
use super::result::COLLAPSED_LINES;
use super::view::{Artifact, HostCall, QuickScriptView};
use crate::transcript::rows::ToolStatus;

/// The live stream on which a running script reports its SDK calls, one
/// JSON event per line (`QUICK_SCRIPT_CALLS_STREAM`).
pub const CALLS_STREAM: &str = "sdk_calls";

/// The outcome of a live row whose call has not finished.
pub const RUNNING: &str = "running";

/// Whether `text` is the placeholder of a completed run that printed nothing:
/// `ok, no output` with an optional one-line `(reason)`.
pub fn is_no_output_text(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("ok, no output") else {
        return false;
    };
    rest.is_empty() || (rest.starts_with(" (") && rest.ends_with(')') && !rest.contains('\n'))
}

/// What a settled `files.edit` / `artifacts.edit` call changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallEdit {
    pub files: u64,
    pub added: u64,
    pub removed: u64,
    pub dry_run: bool,
    /// Per-file `---`/`+++` headers and hunks; may end in a truncation note.
    pub diff: String,
    /// The artifact handle of the full diff, when the stored one was cut.
    pub diff_file: Option<String>,
}

/// The row's edit statistic: `2 files`, `+5`, `−3`, and whether nothing
/// was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditStat {
    pub files: String,
    pub added: String,
    pub removed: String,
    pub dry_run: bool,
}

pub fn edit_stat_parts(edit: &CallEdit) -> EditStat {
    EditStat {
        files: format!(
            "{} file{}",
            edit.files,
            if edit.files == 1 { "" } else { "s" }
        ),
        added: format!("+{}", edit.added),
        removed: format!("−{}", edit.removed),
        dry_run: edit.dry_run,
    }
}

/// The statistic as one phrase, for the disclosure's accessible name.
pub fn edit_stat_label(edit: &CallEdit) -> String {
    let parts = edit_stat_parts(edit);
    let mut out = vec![
        format!("{} changed", parts.files),
        format!("{} added", edit.added),
        format!("{} removed", edit.removed),
    ];
    if parts.dry_run {
        out.push("dry run".into());
    }
    out.join(", ")
}

/// One file's part of an edit diff: its hunks, without the header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    pub diff: String,
}

/// `[diff truncated]` or `[diff truncated; full diff: <handle>]`.
fn is_diff_cut_line(line: &str) -> bool {
    let Some(inner) = line
        .strip_prefix("[diff truncated")
        .and_then(|r| r.strip_suffix(']'))
    else {
        return false;
    };
    inner.is_empty()
        || inner
            .strip_prefix("; full diff: ")
            .is_some_and(|handle| !handle.is_empty() && !handle.chars().any(char::is_whitespace))
}

/// `@@ -a[,b] +c[,d] @@`: the old and new line counts (1 when omitted).
fn hunk_header(line: &str) -> Option<(i64, i64)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let count = |range: &str| -> Option<i64> {
        let (start, count) = match range.split_once(',') {
            Some((start, count)) => (start, Some(count)),
            None => (range, None),
        };
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if !digits(start) {
            return None;
        }
        match count {
            Some(count) if digits(count) => count.parse().ok(),
            Some(_) => None,
            None => Some(1),
        }
    };
    Some((count(old)?, count(new)?))
}

/// Splits an edit call's combined diff into one diff per file. Hunk line
/// counts decide where a hunk ends, so changed lines that look like a file
/// header stay in their hunk. A trailing `[diff truncated…]` line is dropped
/// and reported as cut (`splitEditDiff`).
pub fn split_edit_diff(diff: &str) -> (Vec<FileDiff>, bool) {
    let mut lines: Vec<&str> = diff.split('\n').collect();
    let cut = lines.last().is_some_and(|l| is_diff_cut_line(l));
    if cut {
        lines.pop();
    }
    let mut files: Vec<(String, Vec<&str>)> = Vec::new();
    let (mut old_left, mut new_left) = (0i64, 0i64);
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let in_hunk = old_left > 0 || new_left > 0;
        let next = lines.get(index + 1);
        if !in_hunk
            && line.starts_with("--- ")
            && let Some(next) = next.filter(|n| n.starts_with("+++ "))
        {
            files.push((next[4..].to_string(), Vec::new()));
            index += 2;
            continue;
        }
        let hunk = if in_hunk { None } else { hunk_header(line) };
        if let Some((old, new)) = hunk {
            old_left = old;
            new_left = new;
        } else if in_hunk && !line.starts_with('\\') {
            if line.starts_with('+') {
                new_left -= 1;
            } else if line.starts_with('-') {
                old_left -= 1;
            } else {
                old_left -= 1;
                new_left -= 1;
            }
        }
        if files.is_empty() {
            files.push((String::new(), Vec::new()));
        }
        if let Some((_, file)) = files.last_mut() {
            file.push(line);
        }
        index += 1;
    }
    let files = files
        .into_iter()
        .map(|(path, lines)| FileDiff {
            path,
            diff: lines.join("\n"),
        })
        .filter(|f| !f.path.is_empty() || !f.diff.is_empty())
        .collect();
    (files, cut)
}

/// The SDK-call rows of a running script, from its live `sdk_calls` stream,
/// in call order (`liveQuickScriptCalls`). Lines that don't parse are
/// skipped: the client keeps only the stream's tail, so the first may be cut.
pub fn live_calls(stream: &str) -> Vec<HostCall> {
    let mut rows: Vec<(u64, HostCall)> = Vec::new();
    for line in stream.split('\n').filter(|l| !l.is_empty()) {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let (Some(phase), Some(seq), Some(method)) = (
            event.get("phase").and_then(Value::as_str),
            event.get("seq").and_then(Value::as_u64),
            event.get("method").and_then(Value::as_str),
        ) else {
            continue;
        };
        let summary = event
            .get("summary")
            .and_then(Value::as_str)
            .map(str::to_string);
        let row = match phase {
            "started" => {
                if rows.iter().any(|(s, _)| *s == seq) {
                    continue;
                }
                HostCall {
                    method: method.to_string(),
                    summary,
                    outcome: RUNNING.into(),
                    error: None,
                    duration_ms: None,
                    targets: Vec::new(),
                    edit: None,
                }
            }
            "finished" => {
                let Some(outcome) = event
                    .get("outcome")
                    .and_then(Value::as_str)
                    .filter(|o| matches!(*o, "completed" | "failed" | "denied"))
                else {
                    continue;
                };
                let Some(duration) = event
                    .get("durationMs")
                    .and_then(Value::as_f64)
                    .filter(|d| *d >= 0.)
                else {
                    continue;
                };
                HostCall {
                    method: method.to_string(),
                    summary,
                    outcome: outcome.to_string(),
                    error: event
                        .get("error")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    duration_ms: Some(duration),
                    targets: Vec::new(),
                    edit: None,
                }
            }
            _ => continue,
        };
        match rows.iter_mut().find(|(s, _)| *s == seq) {
            Some((_, existing)) => *existing = row,
            None => rows.push((seq, row)),
        }
    }
    rows.sort_by_key(|(seq, _)| *seq);
    rows.into_iter().map(|(_, row)| row).collect()
}

/// A run of a call summary: text, or an artifact handle that opens its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SummaryPart {
    Text(String),
    /// Index into the view's artifacts.
    Artifact(usize),
}

fn is_handle_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
}

/// Splits `text` at artifact handles (`artifact:<name>`) the run wrote;
/// handles of other artifacts stay text. Exact tokens only: `artifact:a1`
/// does not match `artifact:a10`.
pub fn summary_parts(text: &str, artifacts: &[Artifact]) -> Vec<SummaryPart> {
    let mut parts = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("artifact:") {
        let after = &rest[at + "artifact:".len()..];
        let name_len = after
            .find(|c: char| !is_handle_char(c))
            .unwrap_or(after.len());
        let token = &rest[at..at + "artifact:".len() + name_len];
        plain.push_str(&rest[..at]);
        match (name_len > 0)
            .then(|| artifacts.iter().position(|a| a.handle == token))
            .flatten()
        {
            Some(ix) => {
                if !plain.is_empty() {
                    parts.push(SummaryPart::Text(std::mem::take(&mut plain)));
                }
                parts.push(SummaryPart::Artifact(ix));
            }
            None => plain.push_str(token),
        }
        rest = &rest[at + token.len()..];
    }
    plain.push_str(rest);
    if !plain.is_empty() {
        parts.push(SummaryPart::Text(plain));
    }
    parts
}

/// Everything the quick_script body renders, derived once per row version.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptBody {
    /// The operations the admission scan found, shown until calls exist.
    pub planned: Vec<String>,
    /// The calls shown, and the index of the first among all calls.
    pub calls: Vec<HostCall>,
    pub first_shown: usize,
    /// Calls left out after the shown ones (`+N more`).
    pub more: usize,
    /// Entities the run created.
    pub created: Vec<String>,
    /// Artifacts no shown call summary names, by index.
    pub unnamed_artifacts: Vec<usize>,
    pub end: ScriptEnd,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptEnd {
    /// What the agent received.
    Output(String),
    /// The run failed, timed out or was cancelled and printed nothing.
    Failure(String),
    /// A finished run that printed nothing: `No output.`
    NoOutput,
    Nothing,
}

/// The body of a quick_script card, or `None` when there is nothing to
/// show yet. `expanded` shows every call (the details dialog).
pub fn script_body(
    view: &QuickScriptView,
    status: ToolStatus,
    expanded: bool,
) -> Option<ScriptBody> {
    let total = view.host_calls.len();
    let (first_shown, shown) = if expanded {
        (0, total)
    } else if view.live_calls {
        let first = total.saturating_sub(COLLAPSED_LINES);
        (first, total - first)
    } else {
        (0, total.min(COLLAPSED_LINES))
    };
    let calls = view.host_calls[first_shown..first_shown + shown].to_vec();
    let hidden = total - shown;
    let planned = if total == 0 {
        operation_lines(&view.planned_operations)
    } else {
        Vec::new()
    };
    let output = if is_no_output_text(&view.output) {
        ""
    } else {
        view.output.as_str()
    };
    let failed = view.status.as_deref().is_some_and(|s| s != "completed");
    let finished = view.status.is_some() || status == ToolStatus::Completed;
    let end = if !output.is_empty() {
        ScriptEnd::Output(output.to_string())
    } else if failed {
        ScriptEnd::Failure(
            view.error
                .clone()
                .filter(|e| !e.is_empty())
                .unwrap_or_else(|| view.status.clone().unwrap_or_default().replace('_', " ")),
        )
    } else if finished {
        ScriptEnd::NoOutput
    } else {
        ScriptEnd::Nothing
    };
    let has_summary = total > 0
        || !planned.is_empty()
        || !view.artifacts.is_empty()
        || !view.created.is_empty()
        || end != ScriptEnd::Nothing;
    if !has_summary {
        return None;
    }
    // Every call's summary counts, not only the shown ones (as the web).
    let named: Vec<usize> = view
        .host_calls
        .iter()
        .flat_map(|call| summary_parts(call.summary.as_deref().unwrap_or(""), &view.artifacts))
        .filter_map(|part| match part {
            SummaryPart::Artifact(ix) => Some(ix),
            SummaryPart::Text(_) => None,
        })
        .collect();
    Some(ScriptBody {
        planned,
        calls,
        first_shown: if view.live_calls && !expanded {
            first_shown
        } else {
            0
        },
        more: if view.live_calls && !expanded {
            0
        } else {
            hidden
        },
        created: view.created.clone(),
        unnamed_artifacts: (0..view.artifacts.len())
            .filter(|ix| !named.contains(ix))
            .collect(),
        end,
    })
}

#[cfg(test)]
#[path = "tests/quick_script.rs"]
mod tests;
