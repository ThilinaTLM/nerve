//! A tool call's stored arguments and result as one typed view per tool,
//! ported from `tools/views/tool-result-parser.ts`. Results decode with the
//! per-tool detail types from `nerve-contracts`; a result that does not decode
//! leaves its fields empty, and unknown tools get the generic view.

use nerve_client::contracts::{
    BashResultDetails, ExtensionToolResultDetails, FindResultDetails, GrepResultDetails,
    PythonResultDetails, QuickScriptResultDetails, StoredToolResult,
    StoredToolResultContentBlocksItem as ContentBlock,
    StoredToolResultEntriesItemKind as EntryKind, WebFetchResultDetails, WriteResultDetails,
};
use serde_json::{Map, Value};

use super::args::{
    ArgSource, DEFAULT_ENTRY_LIMIT, StructuredEntry, js_number, redact_structured_value,
};
use super::paths::{basename, relative_path_for_display, resolve_display_path};
use super::result::{
    OutputLimits, as_record, count_logical_lines, details_truncated, diff_stats, output_limits,
    parse_tool_result, result_output_text, trim_match_text,
};
use crate::transcript::rows::{PlannedOperation, PreviewOverflow, ToolRow};

/// Everything the parser reads of a call.
pub struct ParseInput<'a> {
    pub row: &'a ToolRow,
    /// The conversation's working directory.
    pub cwd: &'a str,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToolView {
    Read(ReadView),
    Bash(BashView),
    Python(PythonView),
    Edit(EditView),
    Write(WriteView),
    Grep(GrepView),
    Find(FindView),
    Ls(LsView),
    WebFetch(WebFetchView),
    QuickScript(QuickScriptView),
    Extension(ExtensionView),
    /// Unknown tools, and the tools whose views come with the interactive
    /// work package (`ask_user`, `subagent_*`, `plan_present`).
    Generic(GenericView),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageRef {
    pub asset_id: String,
    pub mime_type: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReadView {
    pub path: Option<String>,
    pub rel_path: Option<String>,
    /// `12 lines`, or `lines 10–19` for a ranged read.
    pub line_label: Option<String>,
    pub line_count: Option<usize>,
    pub image: Option<ImageRef>,
    pub content: Option<String>,
    pub truncated: bool,
    pub limits: Option<OutputLimits>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BackgroundTask {
    pub task_id: String,
    pub status: String,
    pub elapsed_ms: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BashView {
    pub command: Option<String>,
    pub exit_code: Option<i64>,
    pub signal: Option<String>,
    pub background: Option<BackgroundTask>,
    pub output: String,
    pub output_line_count: usize,
    pub saved_to: Option<String>,
    pub truncated: bool,
    /// The output is the live stream, not a stored result.
    pub live: bool,
    pub limits: Option<OutputLimits>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PythonView {
    /// `inline` or `file`.
    pub input_mode: String,
    pub code: Option<String>,
    pub code_line_count: usize,
    pub script_path: Option<String>,
    pub rel_script_path: Option<String>,
    pub exit_code: Option<i64>,
    pub signal: Option<String>,
    pub output: String,
    pub output_line_count: usize,
    pub saved_to: Option<String>,
    pub truncated: bool,
    pub live: bool,
    pub allow_network: Option<bool>,
    pub allow_file_write: Option<bool>,
    pub duration_ms: Option<f64>,
    pub timed_out: bool,
    pub timeout_killed: bool,
    pub env_keys: Vec<String>,
    pub artifact_dir: Option<String>,
    /// Files the script wrote under its artifact directory; handles are
    /// their paths inside it.
    pub artifacts: Vec<Artifact>,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
    pub limits: Option<OutputLimits>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpStatus {
    Applied,
    Failed,
    NotApplied,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditOp {
    pub index: usize,
    pub status: OpStatus,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditView {
    pub path: Option<String>,
    pub rel_path: Option<String>,
    pub operation_count: usize,
    pub operations: Option<Vec<EditOp>>,
    pub applied_count: Option<usize>,
    pub additions: usize,
    pub deletions: usize,
    pub diff: Option<String>,
    pub diff_line_count: usize,
    pub dry_run: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WriteView {
    /// `created` or `overwritten`.
    pub outcome: Option<String>,
    pub path: Option<String>,
    pub rel_path: Option<String>,
    pub bytes: Option<f64>,
    pub line_count: Option<usize>,
    pub char_count: Option<usize>,
    pub content: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub line: u32,
    pub text: String,
    pub open_path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchGroup {
    pub path: String,
    pub open_path: String,
    pub matches: Vec<Match>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GrepView {
    pub pattern: Option<String>,
    pub total_matches: Option<usize>,
    pub total_files: Option<usize>,
    pub match_count: usize,
    pub file_count: usize,
    pub groups: Vec<MatchGroup>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FindView {
    pub pattern: Option<String>,
    pub paths: Vec<String>,
    pub open_paths: Vec<String>,
    pub total_entries: Option<usize>,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKindView {
    File,
    Directory,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LsEntry {
    pub path: String,
    pub kind: EntryKindView,
    pub open_path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LsView {
    pub path: Option<String>,
    pub rel_path: String,
    pub entries: Vec<LsEntry>,
    pub total_entries: Option<usize>,
    pub total: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WebFetchView {
    pub url: Option<String>,
    pub status: Option<u16>,
    pub content_type: Option<String>,
    pub size: Option<f64>,
    pub saved_to: Option<String>,
    pub converted: bool,
    pub content: Option<String>,
    pub limits: Option<OutputLimits>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HostCall {
    pub method: String,
    pub summary: Option<String>,
    /// `completed`, `failed` or `denied`; `running` for a live row.
    pub outcome: String,
    pub error: Option<String>,
    pub duration_ms: Option<f64>,
    /// What the call touched (`jira:issue/SCRUM-1`), for its tooltip.
    pub targets: Vec<String>,
    pub edit: Option<super::quick_script::CallEdit>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Artifact {
    pub handle: String,
    pub path: String,
    pub bytes: u64,
    pub media_type: String,
    pub width: Option<u64>,
    pub height: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuickScriptView {
    pub code: Option<String>,
    pub output: String,
    /// `completed`, `failed`, `timed_out`, `cancelled` or `memory_limit`;
    /// absent while running or without details.
    pub status: Option<String>,
    pub error: Option<String>,
    pub duration_ms: Option<f64>,
    pub output_truncated: bool,
    /// The stored calls, or the live rows while the script runs.
    pub host_calls: Vec<HostCall>,
    /// `host_calls` are live rows of a running script.
    pub live_calls: bool,
    pub planned_operations: Vec<PlannedOperation>,
    pub artifacts: Vec<Artifact>,
    pub created: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExtensionSection {
    pub id: String,
    /// `text`, `markdown`, `links`, `table`, `artifacts`, `code`, ...
    pub kind: String,
    pub label: Option<String>,
    pub value: Value,
    /// Text streaming in while the call runs.
    pub live: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExtensionView {
    pub tool_name: String,
    pub extension: String,
    pub sections: Vec<ExtensionSection>,
    /// Sections hold live text of a running call.
    pub live: bool,
    pub artifacts: Vec<Artifact>,
    /// The result text the agent saw; the fallback without section values.
    pub result_text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenericView {
    pub tool_name: String,
    pub args: Vec<StructuredEntry>,
    pub result: Vec<StructuredEntry>,
    pub result_text: Option<String>,
}

// --- parsing -----------------------------------------------------------------

/// The raw argument value a view reads: the stored preview, else the
/// arguments the call carries.
pub fn raw_args(row: &ToolRow) -> Value {
    if row.args_preview.is_null() {
        Value::Object(row.arguments.clone())
    } else {
        row.args_preview.clone()
    }
}

pub fn resolve_tool_path(path: Option<&str>, cwd: &str) -> Option<String> {
    resolve_display_path(path?, cwd)
}

pub fn relative_path(path: Option<&str>, cwd: &str) -> Option<String> {
    let path = path.filter(|p| !p.is_empty())?;
    if path == cwd {
        return Some(".".to_string());
    }
    relative_path_for_display(path, cwd)
}

fn nonneg_int(value: Option<&Value>) -> Option<usize> {
    let n = value?.as_f64()?;
    (n >= 0.0 && n.fract() == 0.0).then_some(n as usize)
}

fn hidden_count(overflow: Option<&PreviewOverflow>, noun: &str, direction: Option<&str>) -> usize {
    let Some(overflow) = overflow.filter(|o| o.noun == noun) else {
        return 0;
    };
    if let Some(direction) = direction
        && overflow.direction.as_deref() != Some(direction)
    {
        return 0;
    }
    overflow.hidden.max(0.0) as usize
}

fn actual_text_line_count(
    text: Option<&str>,
    overflow: Option<&PreviewOverflow>,
    direction: &str,
    limits: Option<&OutputLimits>,
) -> usize {
    if let Some(displayed) = limits.and_then(|l| l.model_displayed_lines) {
        return displayed as usize;
    }
    count_logical_lines(text) + hidden_count(overflow, "lines", Some(direction))
}

fn exit_code(value: Option<f64>) -> Option<i64> {
    value.filter(|n| n.fract() == 0.0).map(|n| n as i64)
}

fn decode<T: serde::de::DeserializeOwned>(details: Option<&Value>) -> Option<T> {
    serde_json::from_value(details?.clone()).ok()
}

fn enum_text<T: serde::Serialize>(value: &T) -> Option<String> {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
}

fn artifact_list(value: Option<&Value>) -> Vec<Artifact> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(Artifact {
                        handle: item.get("handle")?.as_str()?.to_string(),
                        path: item.get("path")?.as_str()?.to_string(),
                        bytes: item.get("bytes")?.as_u64()?,
                        media_type: item.get("mediaType")?.as_str()?.to_string(),
                        width: item.get("width").and_then(Value::as_u64),
                        height: item.get("height").and_then(Value::as_u64),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn string_arg(args: &Map<String, Value>, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::to_string)
}

pub fn parse_tool_view(input: &ParseInput) -> ToolView {
    let row = input.row;
    let cwd = input.cwd;
    let raw_args = raw_args(row);
    let raw_result = row.result_preview.clone();
    let args = as_record(&raw_args);
    let result = parse_tool_result(&raw_result);
    let details = result.as_ref().and_then(|r| r.details.clone());
    let limits = details.as_ref().and_then(output_limits);
    let truncated = details.as_ref().is_some_and(details_truncated);
    let settled = result.is_some();
    let overflow = row.overflow.as_ref();
    let live_text = (!row.live_output.is_empty()).then(|| row.live_output.combined().text());
    let output = |r: Option<&StoredToolResult>| result_output_text(r, &raw_result, live_text);

    match row.name.as_str() {
        "read" => {
            let path = resolve_tool_path(
                result
                    .as_ref()
                    .and_then(|r| r.path.as_deref())
                    .or(args.get("path").and_then(Value::as_str)),
                cwd,
            );
            let rel_path = relative_path(path.as_deref(), cwd);
            let image = result.as_ref().and_then(|r| {
                r.content_blocks.iter().flatten().find_map(|b| match b {
                    ContentBlock::Image {
                        asset_id,
                        mime_type,
                        ..
                    } => Some(ImageRef {
                        asset_id: asset_id.clone(),
                        mime_type: mime_type.clone(),
                    }),
                    _ => None,
                })
            });
            if image.is_some() {
                return ToolView::Read(ReadView {
                    path,
                    rel_path,
                    line_label: None,
                    line_count: None,
                    image,
                    content: None,
                    truncated: false,
                    limits,
                });
            }
            let content = result.as_ref().and_then(|r| r.content.clone());
            let offset = args.get("offset").and_then(Value::as_f64);
            let has_range = offset.is_some() || args.get("limit").is_some_and(Value::is_number);
            let line_count = content
                .as_deref()
                .map(|c| actual_text_line_count(Some(c), overflow, "head", limits.as_ref()));
            let line_label = line_count.map(|count| match offset {
                Some(start) if has_range && count > 0 => {
                    format!(
                        "lines {}–{}",
                        js_number(start),
                        js_number(start + count as f64 - 1.0)
                    )
                }
                _ => format!("{count} line{}", if count == 1 { "" } else { "s" }),
            });
            ToolView::Read(ReadView {
                path,
                rel_path,
                line_label,
                line_count,
                image: None,
                content,
                truncated,
                limits,
            })
        }
        "bash" | "async_bash" => {
            let typed: Option<BashResultDetails> = decode(details.as_ref());
            let text = output(result.as_ref());
            let output_line_count =
                actual_text_line_count(Some(&text), overflow, "tail", limits.as_ref());
            let details_exit = typed
                .as_ref()
                .and_then(|d| d.extra.get("exitCode"))
                .and_then(Value::as_f64);
            let background = typed
                .as_ref()
                .and(details.as_ref())
                .and_then(|d| d.get("execution"))
                .filter(|e| e.get("disposition").and_then(Value::as_str) == Some("backgrounded"))
                .and_then(|e| {
                    Some(BackgroundTask {
                        task_id: e.get("taskId")?.as_str()?.to_string(),
                        status: e.get("status")?.as_str()?.to_string(),
                        elapsed_ms: e.get("elapsedMs")?.as_f64()?,
                    })
                });
            ToolView::Bash(BashView {
                command: string_arg(&args, "command"),
                exit_code: exit_code(result.as_ref().and_then(|r| r.exit_code).or(details_exit)),
                signal: typed.as_ref().and_then(|d| d.signal.clone().flatten()),
                background,
                output: text,
                output_line_count,
                saved_to: typed.as_ref().and_then(|d| d.full_output_path.clone()),
                truncated,
                live: !settled && live_text.is_some_and(|t| !t.is_empty()),
                limits,
            })
        }
        "python" | "python_exec" => {
            let typed: Option<PythonResultDetails> = decode(details.as_ref());
            let code = string_arg(&args, "code");
            let script_input = string_arg(&args, "path");
            let script_path = resolve_tool_path(
                typed
                    .as_ref()
                    .and_then(|d| d.script_path.as_deref())
                    .or(script_input.as_deref()),
                cwd,
            );
            let text = output(result.as_ref());
            let code_line_count = code.as_deref().map_or(0, |c| {
                count_logical_lines(Some(c)) + hidden_count(overflow, "lines", Some("head"))
            });
            let output_line_count =
                actual_text_line_count(Some(&text), overflow, "tail", limits.as_ref());
            let input_mode = match typed.as_ref() {
                Some(d) => d
                    .input_mode
                    .as_ref()
                    .and_then(enum_text)
                    .unwrap_or_else(|| {
                        if script_path.is_some() {
                            "file"
                        } else {
                            "inline"
                        }
                        .to_string()
                    }),
                None => if script_input.is_some() {
                    "file"
                } else {
                    "inline"
                }
                .to_string(),
            };
            let stream_truncated = |name: &str| {
                details
                    .as_ref()
                    .and_then(|d| d.pointer(&format!("/streams/{name}/truncated")))
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            };
            ToolView::Python(PythonView {
                input_mode,
                code,
                code_line_count,
                rel_script_path: relative_path(script_path.as_deref(), cwd),
                script_path,
                exit_code: exit_code(result.as_ref().and_then(|r| r.exit_code)),
                signal: typed.as_ref().and_then(|d| d.signal.clone().flatten()),
                output: text,
                output_line_count,
                saved_to: typed.as_ref().and_then(|d| d.full_output_path.clone()),
                truncated,
                live: !settled && live_text.is_some_and(|t| !t.is_empty()),
                allow_network: typed.as_ref().and_then(|d| d.allow_network),
                allow_file_write: typed.as_ref().and_then(|d| d.allow_file_write),
                duration_ms: typed.as_ref().and_then(|d| d.duration_ms),
                timed_out: typed.as_ref().and_then(|d| d.timed_out).unwrap_or(false),
                timeout_killed: typed
                    .as_ref()
                    .and_then(|d| d.timeout_killed)
                    .unwrap_or(false),
                env_keys: typed
                    .as_ref()
                    .and_then(|d| d.env_keys.clone())
                    .unwrap_or_default(),
                artifact_dir: typed.as_ref().and_then(|d| d.artifact_dir.clone()),
                artifacts: super::python::artifacts(
                    details.as_ref().and_then(|d| d.get("artifacts")),
                    typed.as_ref().and_then(|d| d.artifact_dir.as_deref()),
                ),
                stdout_truncated: stream_truncated("stdout"),
                stderr_truncated: stream_truncated("stderr"),
                limits,
            })
        }
        "edit" => {
            let path = resolve_tool_path(
                result
                    .as_ref()
                    .and_then(|r| r.path.as_deref())
                    .or(args.get("path").and_then(Value::as_str)),
                cwd,
            );
            let raw = details.as_ref().map(as_record).unwrap_or_default();
            let typed = details.as_ref().and_then(|d| {
                serde_json::from_value::<nerve_client::contracts::EditOperationResultDetails>(
                    d.clone(),
                )
                .ok()
            });
            let edits = args
                .get("edits")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let operation_count = match &typed {
                Some(t) => t.operation_count as usize,
                None => nonneg_int(raw.get("operationCount")).unwrap_or(edits),
            };
            let diff = match &typed {
                Some(t) => t.diff.clone(),
                None => raw.get("diff").and_then(Value::as_str).map(str::to_string),
            };
            let diff_line_count = count_logical_lines(diff.as_deref())
                + hidden_count(overflow, "lines", Some("tail"));
            let (additions, deletions) = diff_stats(diff.as_deref());
            let operations = raw.get("operations").and_then(Value::as_array).map(|ops| {
                ops.iter()
                    .enumerate()
                    .filter_map(|(index, op)| {
                        let status = match op.get("status").and_then(Value::as_str)? {
                            "applied" => OpStatus::Applied,
                            "failed" => OpStatus::Failed,
                            "not_applied" => OpStatus::NotApplied,
                            _ => return None,
                        };
                        Some(EditOp {
                            index: nonneg_int(op.get("sourceIndex"))
                                .or_else(|| nonneg_int(op.get("index")))
                                .unwrap_or(index),
                            status,
                            error: op.get("error").and_then(Value::as_str).map(str::to_string),
                        })
                    })
                    .collect()
            });
            ToolView::Edit(EditView {
                rel_path: relative_path(path.as_deref(), cwd),
                path,
                operation_count,
                operations,
                applied_count: match &typed {
                    Some(t) => t.applied_count.map(|n| n as usize),
                    None => nonneg_int(raw.get("appliedCount")),
                },
                additions,
                deletions,
                diff,
                diff_line_count,
                dry_run: match &typed {
                    Some(t) => t.dry_run,
                    None => raw.get("dryRun").and_then(Value::as_bool),
                },
            })
        }
        "write" => {
            let path = resolve_tool_path(
                result
                    .as_ref()
                    .and_then(|r| r.path.as_deref())
                    .or(args.get("path").and_then(Value::as_str)),
                cwd,
            );
            let content = string_arg(&args, "content");
            let structured: Option<WriteResultDetails> = decode(details.as_ref());
            let bytes = structured
                .as_ref()
                .and_then(|s| s.bytes.map(|b| b as f64))
                .or_else(|| {
                    result
                        .as_ref()
                        .and_then(|r| r.content.as_deref())
                        .and_then(wrote_bytes)
                });
            let line_count = content.as_deref().map(|c| {
                count_logical_lines(Some(c)) + hidden_count(overflow, "lines", Some("tail"))
            });
            ToolView::Write(WriteView {
                outcome: structured.and_then(|s| s.outcome.as_ref().and_then(enum_text)),
                rel_path: relative_path(path.as_deref(), cwd),
                path,
                bytes,
                line_count,
                char_count: content.as_ref().map(|c| c.chars().count()),
                content,
            })
        }
        "grep" => {
            let pattern = string_arg(&args, "pattern");
            let root = resolve_tool_path(result.as_ref().and_then(|r| r.path.as_deref()), cwd)
                .or_else(|| {
                    resolve_tool_path(
                        Some(args.get("path").and_then(Value::as_str).unwrap_or(".")),
                        cwd,
                    )
                })
                .unwrap_or_else(|| cwd.to_string());
            let mut groups: Vec<MatchGroup> = Vec::new();
            let mut total = 0;
            for m in result.iter().flat_map(|r| r.matches.iter().flatten()) {
                total += 1;
                let open_path = resolve_tool_path(Some(&m.path), &root).unwrap_or(m.path.clone());
                let entry = Match {
                    line: m.line as u32,
                    text: trim_match_text(&m.text),
                    open_path,
                };
                match groups.iter_mut().find(|g| g.path == m.path) {
                    Some(group) => group.matches.push(entry),
                    None => groups.push(MatchGroup {
                        path: m.path.clone(),
                        open_path: entry.open_path.clone(),
                        matches: vec![entry],
                    }),
                }
            }
            let totals: Option<GrepResultDetails> = decode(details.as_ref());
            let total_matches = totals
                .as_ref()
                .and_then(|t| t.total_matches.map(|n| n as usize));
            let total_files = totals
                .as_ref()
                .and_then(|t| t.total_files.map(|n| n as usize));
            ToolView::Grep(GrepView {
                pattern,
                total_matches,
                total_files,
                match_count: total_matches
                    .unwrap_or(total + hidden_count(overflow, "matches", Some("head"))),
                file_count: total_files.unwrap_or(groups.len()),
                groups,
            })
        }
        "find" => {
            let root = resolve_tool_path(result.as_ref().and_then(|r| r.path.as_deref()), cwd)
                .or_else(|| {
                    resolve_tool_path(
                        Some(args.get("path").and_then(Value::as_str).unwrap_or(".")),
                        cwd,
                    )
                })
                .unwrap_or_else(|| cwd.to_string());
            let entries = result
                .as_ref()
                .and_then(|r| r.entries.as_deref())
                .unwrap_or_default();
            let paths: Vec<String> = entries.iter().map(|e| e.path.clone()).collect();
            let open_paths = entries
                .iter()
                .map(|e| resolve_tool_path(Some(&e.path), &root).unwrap_or(e.path.clone()))
                .collect();
            let total_entries = decode::<FindResultDetails>(details.as_ref())
                .and_then(|d| d.total_entries.map(|n| n as usize));
            ToolView::Find(FindView {
                pattern: string_arg(&args, "pattern"),
                count: total_entries
                    .unwrap_or(paths.len() + hidden_count(overflow, "files", Some("head"))),
                paths,
                open_paths,
                total_entries,
            })
        }
        "ls" => {
            let path = resolve_tool_path(
                result
                    .as_ref()
                    .and_then(|r| r.path.as_deref())
                    .or(args.get("path").and_then(Value::as_str)),
                cwd,
            );
            let base = path.clone().unwrap_or_else(|| cwd.to_string());
            let entries: Vec<LsEntry> = result
                .iter()
                .flat_map(|r| r.entries.iter().flatten())
                .map(|e| LsEntry {
                    path: e.path.clone(),
                    kind: match e.kind {
                        EntryKind::File => EntryKindView::File,
                        EntryKind::Directory => EntryKindView::Directory,
                        EntryKind::Other => EntryKindView::Other,
                    },
                    open_path: resolve_tool_path(Some(&e.path), &base).unwrap_or(e.path.clone()),
                })
                .collect();
            let total_entries = decode::<FindResultDetails>(details.as_ref())
                .and_then(|d| d.total_entries.map(|n| n as usize));
            ToolView::Ls(LsView {
                rel_path: relative_path(path.as_deref(), cwd).unwrap_or_else(|| ".".into()),
                path,
                total: total_entries
                    .unwrap_or(entries.len() + hidden_count(overflow, "entries", Some("head"))),
                entries,
                total_entries,
            })
        }
        "web_fetch" => {
            let data: Option<WebFetchResultDetails> = decode(details.as_ref());
            ToolView::WebFetch(WebFetchView {
                url: data
                    .as_ref()
                    .map(|d| d.url.clone())
                    .or_else(|| string_arg(&args, "url")),
                status: data.as_ref().map(|d| d.status as u16),
                content_type: data.as_ref().map(|d| d.content_type.clone()),
                size: data.as_ref().map(|d| d.size),
                saved_to: data.as_ref().and_then(|d| d.saved_to.clone()),
                converted: data.as_ref().is_some_and(|d| d.converted),
                content: result.as_ref().and_then(|r| r.content.clone()),
                limits,
            })
        }
        "quick_script" => {
            let data: Option<QuickScriptResultDetails> = decode(details.as_ref());
            // While running, the live stream carries SDK-call rows, never
            // script output.
            let live_calls = if settled {
                Vec::new()
            } else {
                row.live_output
                    .stream(super::quick_script::CALLS_STREAM)
                    .map(|ring| super::quick_script::live_calls(ring.text()))
                    .unwrap_or_default()
            };
            let stored_calls = data.as_ref().map(|d| {
                d.host_calls
                    .iter()
                    .map(|c| HostCall {
                        method: c.method.clone(),
                        summary: c.summary.clone(),
                        outcome: enum_text(&c.outcome).unwrap_or_default(),
                        error: c.error.clone(),
                        duration_ms: Some(c.duration_ms),
                        targets: c.targets.clone().unwrap_or_default(),
                        edit: c.edit.as_ref().map(|e| super::quick_script::CallEdit {
                            files: e.files,
                            added: e.added,
                            removed: e.removed,
                            dry_run: e.dry_run == Some(true),
                            diff: e.diff.clone(),
                            diff_file: e.diff_file.clone(),
                        }),
                    })
                    .collect::<Vec<_>>()
            });
            ToolView::QuickScript(QuickScriptView {
                code: string_arg(&args, "code"),
                output: result_output_text(result.as_ref(), &raw_result, None),
                status: data.as_ref().and_then(|d| enum_text(&d.status)),
                error: data.as_ref().and_then(|d| d.error.clone()),
                duration_ms: data.as_ref().map(|d| d.duration_ms),
                output_truncated: data
                    .as_ref()
                    .and_then(|d| d.output_truncated)
                    .unwrap_or(false),
                live_calls: stored_calls.is_none() && !live_calls.is_empty(),
                host_calls: stored_calls.unwrap_or(live_calls),
                planned_operations: row
                    .supervision
                    .as_ref()
                    .map(|s| s.operations.clone())
                    .unwrap_or_default(),
                artifacts: artifact_list(details.as_ref().and_then(|d| d.get("artifacts"))),
                created: data
                    .as_ref()
                    .and_then(|d| d.created.clone())
                    .unwrap_or_default(),
            })
        }
        name => {
            // Core tools of the interactive work package render generically
            // until their views exist; an extension tool's result lists the
            // sections to show.
            let ext: Option<ExtensionToolResultDetails> = decode(details.as_ref());
            if let Some(ext) = ext
                && !matches!(
                    name,
                    "ask_user"
                        | "plan_present"
                        | "subagent_prompt"
                        | "subagent_status"
                        | "subagent_stop"
                )
            {
                return ToolView::Extension(ExtensionView {
                    tool_name: name.to_string(),
                    extension: ext.extension.clone(),
                    sections: ext
                        .sections
                        .iter()
                        .map(|s| ExtensionSection {
                            id: s.id.clone(),
                            kind: enum_text(&s.type_).unwrap_or_default(),
                            label: s.label.clone(),
                            value: s.value.clone(),
                            live: false,
                        })
                        .collect(),
                    live: false,
                    artifacts: artifact_list(ext.extra.get("artifacts")),
                    result_text: output(result.as_ref()),
                });
            }
            let text = output(result.as_ref());
            let safe_text = (!text.is_empty()).then(|| {
                let redacted = redact_structured_value("result", &Value::String(text));
                redacted.chars().take(6_000).collect::<String>()
            });
            ToolView::Generic(GenericView {
                tool_name: name.to_string(),
                args: ArgSource::new(
                    match &raw_args {
                        Value::Object(map) => Some(map),
                        _ => None,
                    },
                    None,
                    &Value::Null,
                )
                .structured_entries(DEFAULT_ENTRY_LIMIT),
                result: ArgSource::new(
                    match &raw_result {
                        Value::Object(map) => Some(map),
                        _ => None,
                    },
                    None,
                    &Value::Null,
                )
                .structured_entries(DEFAULT_ENTRY_LIMIT),
                result_text: safe_text,
            })
        }
    }
}

/// `Wrote 123 bytes` in a write result's text.
fn wrote_bytes(text: &str) -> Option<f64> {
    let rest = &text[text.find("Wrote ")? + "Wrote ".len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || !rest[digits.len()..].starts_with(" bytes") {
        return None;
    }
    digits.parse().ok()
}

/// A file name for a path (its last component).
pub fn file_name(path: &str) -> &str {
    basename(path)
}

#[cfg(test)]
#[path = "tests/view.rs"]
mod tests;
