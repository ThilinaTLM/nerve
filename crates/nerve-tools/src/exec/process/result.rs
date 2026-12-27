//! The result of a finished process: the model's text, the streams as they are shown,
//! and the files that hold what was cut.

use std::path::{Path, PathBuf};

use nerve_compat::{date, number, text, utf16};
use nerve_contracts::{AgentResultProfileId, ToolExecutionResult};
use serde_json::{Map, Value, json};

use super::Closed;
use crate::ToolError;
use crate::output::{
    BoundedText, Direction, bound_text, count_lines, split_lines, truncate_head, truncate_line,
    truncate_tail,
};
use crate::projection::{
    ProcessTextInput, ProjectedText, RecoveryText, process_footer, process_text,
};

const INLINE_MAX_BYTES: usize = 32 * 1024;
const INLINE_MAX_LINES: usize = 500;
const INLINE_MAX_LINE_CHARS: usize = 2000;
const PREVIEW_EDGE_LINES: usize = 40;
const PREVIEW_EDGE_MAX_BYTES: usize = 8 * 1024;
const PREVIEW_MAX_LINE_CHARS: usize = 500;

/// What a tool adds to the result of its process.
pub struct ProcessResult<'a> {
    pub closed: Closed,
    /// Subject of the notes: `Python`.
    pub subject: &'static str,
    /// Names the transcript file of a call without an artifact folder.
    pub file_prefix: &'static str,
    /// Where the combined output is saved.
    pub artifact_dir: Option<&'a Path>,
    /// The tool's details, with its own `outputLimits` if it has artifacts.
    pub details: Map<String, Value>,
    /// Lines kept with the exit status, such as the list of files a script wrote.
    pub footer_lines: Vec<String>,
    /// When set, the content is the final model view for this profile, and its snapshot
    /// is returned in the details.
    pub profile: Option<AgentResultProfileId>,
}

fn format_lines(lines: usize) -> String {
    format!("{lines} line{}", if lines == 1 { "" } else { "s" })
}

fn format_bytes(bytes: usize) -> String {
    number::format_byte_size(bytes as u64)
}

fn stats(text: &str) -> String {
    format!(
        "{}, {}",
        format_bytes(text.len()),
        format_lines(count_lines(text))
    )
}

fn exceeds_inline(text: &str) -> bool {
    text.len() > INLINE_MAX_BYTES || count_lines(text) > INLINE_MAX_LINES
}

fn bound(text: &str) -> BoundedText {
    bound_text(
        text,
        INLINE_MAX_BYTES,
        INLINE_MAX_LINES,
        INLINE_MAX_LINE_CHARS,
    )
}

struct Preview {
    text: String,
    omitted_lines: usize,
    omitted_bytes: usize,
}

fn preview_section(lines: &[&str], head: bool) -> String {
    let joined = lines
        .iter()
        .map(|line| truncate_line(line, PREVIEW_MAX_LINE_CHARS).0)
        .collect::<Vec<_>>()
        .join("\n");
    let cut = if head {
        truncate_head(&joined, lines.len(), PREVIEW_EDGE_MAX_BYTES)
    } else {
        truncate_tail(&joined, lines.len(), PREVIEW_EDGE_MAX_BYTES)
    };
    if !cut.truncated() {
        return cut.text;
    }
    let mut omitted = Vec::new();
    if cut.omitted_lines > 0 {
        omitted.push(format_lines(cut.omitted_lines));
    }
    if cut.omitted_bytes > 0 {
        omitted.push(format_bytes(cut.omitted_bytes));
    }
    let marker = format!(
        "[preview section truncated: omitted {}]",
        omitted.join(", ")
    );
    if head {
        format!("{}\n{marker}", cut.text)
    } else {
        format!("{marker}\n{}", cut.text)
    }
}

/// The first and the last lines of a large output.
fn head_tail_preview(text: &str) -> Preview {
    let lines = split_lines(text);
    if lines.is_empty() {
        return Preview {
            text: String::new(),
            omitted_lines: 0,
            omitted_bytes: 0,
        };
    }
    let head = PREVIEW_EDGE_LINES.min(lines.len());
    let tail_start = head.max(lines.len().saturating_sub(PREVIEW_EDGE_LINES));
    let omitted = tail_start - head;
    let mut out = format!(
        "Preview — first {}:\n{}",
        format_lines(head),
        preview_section(&lines[..head], true)
    );
    if tail_start < lines.len() {
        out.push_str("\n\n");
        if omitted > 0 {
            out.push_str(&format!(
                "[... omitted {} between preview sections ...]\n\n",
                format_lines(omitted)
            ));
        }
        out.push_str(&format!(
            "Preview — last {}:\n{}",
            format_lines(lines.len() - tail_start),
            preview_section(&lines[tail_start..], false)
        ));
    }
    Preview {
        omitted_lines: omitted,
        omitted_bytes: text.len().saturating_sub(out.len()),
        text: out,
    }
}

fn bounded_notice(bounded: &BoundedText, label: &str, hint: Option<String>) -> String {
    if !bounded.truncated {
        return bounded.text.clone();
    }
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let mut parts = Vec::new();
    if bounded.truncated_lines > 0 {
        parts.push(format!(
            "{} overlong line{} capped at {} characters",
            bounded.truncated_lines,
            plural(bounded.truncated_lines),
            bounded.max_line_chars
        ));
    }
    if bounded.omitted_lines > 0 {
        parts.push(format!(
            "{} omitted line{}",
            bounded.omitted_lines,
            plural(bounded.omitted_lines)
        ));
    }
    if bounded.omitted_bytes > 0 {
        parts.push(format!("{} omitted", format_bytes(bounded.omitted_bytes)));
    }
    let summary = if parts.is_empty() {
        "bounded".to_owned()
    } else {
        parts.join(", ")
    };
    let hint = hint.map(|hint| format!(" {hint}")).unwrap_or_default();
    let notice = format!("[...{label} truncated: {summary}.{hint}]");
    if bounded.text.is_empty() {
        notice
    } else {
        format!("{}\n\n{notice}", bounded.text)
    }
}

/// One stream as the result shows it, and what was cut of it.
fn stream(label: &str, text: &str, saved_to: Option<&str>) -> (String, Value) {
    let large = exceeds_inline(text);
    let bounded = bound(text);
    let truncated = large || bounded.truncated;
    let preview = large.then(|| head_tail_preview(text));
    let shown = match &preview {
        Some(preview) if preview.text.is_empty() => String::new(),
        Some(preview) => format!(
            "[{label} exceeded inline limits; showing first/last preview]\n{}",
            preview.text
        ),
        None => bounded_notice(&bounded, label, None),
    };
    let mut details = json!({
        "bytes": text.len(),
        "lines": count_lines(text),
        "displayedBytes": shown.len(),
        "displayedLines": count_lines(&shown),
        "truncated": truncated,
        "omittedLines": preview.as_ref().map_or(bounded.omitted_lines, |p| p.omitted_lines),
        "omittedBytes": preview.as_ref().map_or(bounded.omitted_bytes, |p| p.omitted_bytes),
        "truncatedLines": if preview.is_some() { 0 } else { bounded.truncated_lines },
        "direction": if preview.is_some() { Direction::HeadTail } else { bounded.direction },
    });
    if truncated {
        details["maxLineChars"] = bounded.max_line_chars.into();
    }
    if let Some(saved) = saved_to {
        details["savedTo"] = saved.into();
    }
    (shown, details)
}

fn io_error(error: std::io::Error, call: &str, path: &Path) -> ToolError {
    crate::exec::files::failed(&error, call, Some(path))
}

/// A directory and a file only this user can read.
async fn write_private(directory: &Path, path: &Path, content: Vec<u8>) -> Result<(), ToolError> {
    let mut builder = tokio::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    builder
        .create(directory)
        .await
        .map_err(|error| io_error(error, "mkdir", directory))?;
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let failed = |error| io_error(error, "open", path);
    let mut file = options.open(path).await.map_err(failed)?;
    tokio::io::AsyncWriteExt::write_all(&mut file, &content)
        .await
        .map_err(failed)?;
    tokio::io::AsyncWriteExt::flush(&mut file)
        .await
        .map_err(failed)
}

/// A transcript in the temporary folder, for calls without an artifact folder.
async fn write_transcript(prefix: &str, text: &str) -> Result<PathBuf, ToolError> {
    let directory = std::env::temp_dir().join("nerve-tool-outputs");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64);
    let stamp = date::to_iso_string(now)
        .unwrap_or_default()
        .replace([':', '.'], "-");
    let path = directory.join(format!("{prefix}-{stamp}-{}.log", uuid::Uuid::new_v4()));
    write_private(&directory, &path, text.as_bytes().to_vec()).await?;
    Ok(path)
}

pub async fn build_result(input: ProcessResult<'_>) -> Result<ToolExecutionResult, ToolError> {
    let ProcessResult {
        closed,
        subject,
        file_prefix,
        artifact_dir,
        mut details,
        footer_lines,
        profile,
    } = input;
    let stdout = text::decode_utf8(&closed.output.stdout).into_owned();
    let stderr = text::decode_utf8(&closed.output.stderr).into_owned();
    let combined = text::decode_utf8(&closed.output.combined).into_owned();
    let signal = closed.signal.as_deref();
    let exit_code = if closed.timed_out {
        124
    } else {
        closed
            .code
            .unwrap_or(if signal.is_some() { 128 } else { 0 })
    };
    let has_output = !combined.is_empty();
    let bounded = bound(&combined);

    // One raw capture in arrival order, so line numbers in notices match the file.
    let recovery = match artifact_dir.filter(|_| has_output) {
        Some(directory) => {
            let path = directory.join("output.txt");
            let content = closed.output.combined.clone();
            let bytes = content.len();
            write_private(directory, &path, content).await?;
            Some((path.to_string_lossy().into_owned(), bytes))
        }
        None => None,
    };
    let exceeds_agent_inline = has_output
        && profile.is_some_and(|profile| !crate::projection::fits_inline(profile, &combined));
    let full_output = match &recovery {
        Some((path, _)) => Some(path.clone()),
        None if (has_output && bounded.truncated) || exceeds_agent_inline => Some(
            write_transcript(file_prefix, &combined)
                .await?
                .to_string_lossy()
                .into_owned(),
        ),
        None => None,
    };

    let (stdout_text, stdout_details) = stream("stdout", &stdout, None);
    let (stderr_text, stderr_details) = stream("stderr", &stderr, None);
    let (_, combined_details) = stream("output", &combined, full_output.as_deref());
    let preview = (has_output && exceeds_inline(&combined)).then(|| head_tail_preview(&combined));
    let truncation = match &preview {
        Some(preview) => Some(json!({
            "text": preview.text,
            "truncated": true,
            "omittedLines": preview.omitted_lines,
            "omittedBytes": preview.omitted_bytes,
            "direction": "head_tail",
        })),
        None if bounded.truncated => serde_json::to_value(&bounded).ok(),
        None => None,
    };

    let mut footer = footer_lines;
    if closed.timed_out {
        footer.push(
            closed
                .timeout_message
                .clone()
                .unwrap_or_else(|| format!("{subject} timed out and was killed.")),
        );
    }
    let exit_footer = process_footer(
        Some(exit_code.into()),
        None,
        signal,
        closed.timed_out,
        Some(closed.duration_ms as f64),
    );
    let projection: Option<ProjectedText> = profile.filter(|_| has_output).map(|profile| {
        let header = footer
            .iter()
            .map(String::as_str)
            .chain([exit_footer.as_str()])
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let body = if footer.is_empty() {
            combined.clone()
        } else {
            let newline = if combined.ends_with('\n') { "" } else { "\n" };
            format!("{combined}{newline}{}", footer.join("\n"))
        };
        process_text(ProcessTextInput {
            header: &header,
            inline: &format!("{body}\n{exit_footer}"),
            output: &combined,
            combined: full_output.as_ref().map(|path| RecoveryText {
                path: path.clone(),
                bytes: combined.len() as u64,
            }),
            stdout: None,
            stderr: None,
            profile,
        })
    });

    let shown = |body: &str, note: &str, hint: &str| {
        let signal = signal.map(|s| format!(", signal: {s}")).unwrap_or_default();
        [
            format!("{subject} output {note} and was saved to:"),
            full_output.clone().unwrap_or_default(),
            String::new(),
            format!("Combined output: {}", stats(&combined)),
            format!("stdout: {}", stats(&stdout)),
            format!("stderr: {}", stats(&stderr)),
            format!("exitCode: {exit_code}{signal}"),
            String::new(),
            body.to_owned(),
            String::new(),
            hint.to_owned(),
        ]
        .join("\n")
    };
    let mut content = match (&projection, &preview) {
        (Some(projection), _) => projection.text.clone(),
        (None, Some(preview)) => shown(
            &preview.text,
            "exceeded inline limits",
            "Use read with offset/limit or grep on the saved transcript to inspect specific sections.",
        ),
        (None, None) if has_output && bounded.truncated => {
            let hint = full_output
                .as_ref()
                .map(|path| format!("Full output saved to {path}."));
            shown(
                &bounded_notice(&bounded, "output", hint),
                "contained overlong lines",
                "Use read with byteOffset/byteLimit, offset/limit, or grep on the saved transcript to inspect omitted content.",
            )
        }
        (None, None) if has_output => combined.clone(),
        (None, None) => "(no output)".to_owned(),
    };
    if projection.is_none() && profile.is_some() {
        content = std::iter::once(content)
            .chain(footer)
            .chain([exit_footer])
            .collect::<Vec<_>>()
            .join("\n");
    } else if !footer.is_empty() {
        if !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(&footer.join("\n"));
    }

    let limits = output_limits(
        details.get("outputLimits"),
        &combined,
        &bounded,
        preview.as_ref(),
        full_output.as_deref(),
        recovery.as_ref(),
    );
    details.insert("exitCode".into(), exit_code.into());
    details.insert("durationMs".into(), closed.duration_ms.into());
    details.insert("timedOut".into(), closed.timed_out.into());
    details.insert("timeoutKilled".into(), closed.timed_out.into());
    details.insert("processStatusIncluded".into(), profile.is_some().into());
    if let Some(snapshot) = projection.and_then(|p| p.snapshot) {
        let snapshot =
            serde_json::to_value(snapshot).map_err(|e| ToolError::message(e.to_string()))?;
        details.insert("agentProjectionSnapshot".into(), snapshot);
    }
    if let Some(truncation) = truncation {
        details.insert("truncation".into(), truncation);
    }
    match limits {
        Some(limits) => {
            details.insert("outputLimits".into(), limits);
        }
        None => {
            details.shift_remove("outputLimits");
        }
    }
    details.insert(
        "streams".into(),
        json!({
            "stdout": stdout_details,
            "stderr": stderr_details,
            "combined": combined_details,
        }),
    );
    if let Some(path) = &full_output {
        details.insert("fullOutputPath".into(), path.clone().into());
    }
    details.insert("signal".into(), signal.into());

    serde_json::from_value(json!({
        "stdout": stdout_text,
        "stderr": stderr_text,
        "exitCode": exit_code,
        "content": content,
        "contentBlocks": [{ "type": "text", "text": content }],
        "details": details,
    }))
    .map_err(|error| ToolError::message(error.to_string()))
}

fn output_limits(
    existing: Option<&Value>,
    combined: &str,
    bounded: &BoundedText,
    preview: Option<&Preview>,
    full_output: Option<&str>,
    recovery: Option<&(String, usize)>,
) -> Option<Value> {
    let chars = utf16::len(combined);
    let execution = match preview {
        Some(preview) => Some(json!({
            "truncated": true,
            "direction": "head_tail",
            "originalBytes": combined.len(),
            "displayedBytes": preview.text.len(),
            "omittedBytes": preview.omitted_bytes,
            "originalChars": chars,
            "displayedChars": utf16::len(&preview.text),
            "omittedChars": chars.saturating_sub(utf16::len(&preview.text)),
            "originalLines": count_lines(combined),
            "displayedLines": count_lines(&preview.text),
            "omittedLines": preview.omitted_lines,
            "truncatedLines": 0,
            "maxBytes": INLINE_MAX_BYTES,
            "maxLines": INLINE_MAX_LINES,
            "maxLineChars": INLINE_MAX_LINE_CHARS,
        })),
        None if bounded.truncated => serde_json::to_value(bounded).ok(),
        None => None,
    };
    let mut artifacts: Vec<Value> = existing
        .and_then(|limits| limits["artifacts"].as_array())
        .cloned()
        .unwrap_or_default();
    if let Some((path, bytes)) = recovery {
        artifacts.push(json!({
            "id": "combined",
            "role": "overflow_recovery",
            "path": path,
            "format": { "kind": "text", "mediaType": "text/plain", "encoding": "utf-8" },
            "bytes": bytes,
            "label": "Retained combined output",
            "recommendedTools": ["read", "grep"],
        }));
    } else if let Some(path) = full_output {
        artifacts.push(json!({
            "kind": "full_output",
            "path": path,
            "label": "Full output",
            "bytes": combined.len(),
            "chars": chars,
            "lines": count_lines(combined),
        }));
    }
    if execution.is_none() && artifacts.is_empty() && existing.is_none() {
        return None;
    }
    let mut limits = existing
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(execution) = execution {
        limits.insert("execution".into(), execution);
    }
    if !artifacts.is_empty() {
        limits.insert("artifacts".into(), artifacts.into());
    }
    Some(limits.into())
}
