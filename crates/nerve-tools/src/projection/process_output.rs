//! Output of a process for the model: an overview that the result service leaves as it is,
//! or a bounded page of lines.

use std::path::{Path, PathBuf};

use nerve_compat::{number, text};
use nerve_contracts::{
    AgentProjectionSnapshot, AgentResultProfileId, AgentResultStrategyId, ToolArtifactAccess,
    ToolArtifactFormat, ToolArtifactFormatEncoding, ToolArtifactFormatKind, ToolArtifactRole,
    ValidatedToolArtifact, ValidatedToolArtifactAvailability,
    ValidatedToolArtifactRecommendedToolsItem as Tool, ValidatedToolArtifactSize,
};

use super::candidates::shorten;
use super::strategies::split_lines;
use super::values::joined_text;
use super::{Block, Candidate, profiles};

/// Durations at or below this are omitted from the footer.
const FOOTER_MIN_DURATION_MS: f64 = 1000.0;

/// The one exit line for process output: `exit 0`, `exit 1 · 12.4s`,
/// `timed out · exit 124 · 30.0s`, `signal SIGKILL · exit 128`.
pub fn process_footer(
    exit_code: Option<f64>,
    status: Option<&str>,
    signal: Option<&str>,
    timed_out: bool,
    duration_ms: Option<f64>,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    let status = status.filter(|s| !s.is_empty());
    if timed_out {
        parts.push("timed out".to_owned());
    }
    if let Some(signal) = signal.filter(|s| !s.is_empty()) {
        parts.push(format!("signal {signal}"));
    }
    if let Some(code) = exit_code {
        // Terminal statuses other than a plain exit stay visible next to the code.
        if let Some(status) = status
            && !["completed", "failed", "running"].contains(&status)
        {
            parts.push(status.to_owned());
        }
        parts.push(format!("exit {}", number::to_js_string(code)));
    } else if let Some(status) = status.filter(|s| *s != "completed") {
        parts.push(status.to_owned());
    } else if parts.is_empty() {
        parts.push("exit unknown".to_owned());
    }
    if let Some(duration) = duration_ms.filter(|d| *d > FOOTER_MIN_DURATION_MS) {
        parts.push(format!("{}s", number::to_fixed(duration / 1000.0, 1)));
    }
    parts.join(" · ")
}

/// A file that holds the whole of a stream.
#[derive(Debug, Clone)]
pub struct RecoveryText {
    pub path: String,
    pub bytes: u64,
}

pub struct ProcessTextInput<'a> {
    /// Status lines kept whole above a reduced view.
    pub header: &'a str,
    /// The exact text shown when everything fits.
    pub inline: &'a str,
    /// Output lines that a reduced view cuts.
    pub output: &'a str,
    pub combined: Option<RecoveryText>,
    pub stdout: Option<RecoveryText>,
    pub stderr: Option<RecoveryText>,
    /// `ProcessOutput` or `ScriptOutput`.
    pub profile: AgentResultProfileId,
}

#[derive(Debug, Clone)]
pub struct ProjectedText {
    pub text: String,
    /// Present for overviews; pages are bounded reads, not reductions.
    pub snapshot: Option<AgentProjectionSnapshot>,
}

/// The process policy's head/tail view, for producers that project before the result
/// service does, so that the second pass changes nothing.
pub fn process_text(input: ProcessTextInput<'_>) -> ProjectedText {
    let recovery = |id: &str, file: &RecoveryText| ValidatedToolArtifact {
        version: Default::default(),
        id: id.to_owned(),
        label: id.to_owned(),
        role: ToolArtifactRole::OverflowRecovery,
        availability: ValidatedToolArtifactAvailability::Available,
        access: ToolArtifactAccess::AgentFile {
            path: file.path.clone(),
        },
        format: ToolArtifactFormat {
            kind: ToolArtifactFormatKind::Text,
            media_type: "text/plain".to_owned(),
            encoding: Some(ToolArtifactFormatEncoding::Utf8),
        },
        size: ValidatedToolArtifactSize {
            bytes: file.bytes,
            lines: None,
            items: None,
            item_kind: None,
        },
        recommended_tools: vec![Tool::Read, Tool::Grep],
        unavailable_reason: None,
    };
    let artifacts = match &input.combined {
        Some(combined) => vec![recovery("combined", combined)],
        None => [("stdout", &input.stdout), ("stderr", &input.stderr)]
            .into_iter()
            .filter_map(|(id, file)| file.as_ref().map(|file| recovery(id, file)))
            .collect(),
    };
    let mut status = Vec::new();
    if !input.header.is_empty() {
        status.push(Block::text(input.header));
    }
    let candidate = Candidate {
        blocks: vec![Block::text(input.inline)],
        status,
        body: Some(input.output.to_owned()),
        artifacts,
        ..Candidate::default()
    };
    let projected = super::projector::project_candidate(
        candidate,
        input.profile,
        AgentResultStrategyId::HeadTail,
        false,
    );
    ProjectedText {
        text: joined_text(&projected.blocks),
        snapshot: Some(projected.snapshot),
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProcessOutput {
    pub stdout: Option<String>,
    pub stderr: Option<String>,
    pub output: Option<String>,
    pub stdout_file: Option<PathBuf>,
    pub stderr_file: Option<PathBuf>,
    pub combined_file: Option<PathBuf>,
    pub status: Option<String>,
    pub exit_code: Option<i64>,
    pub capture_truncated: bool,
    /// Asks for a page of lines instead of the overview.
    pub page: Option<Page>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Page {
    pub offset: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProcessOutputError {
    #[error("Invalid line offset")]
    Offset,
    #[error("Invalid line limit")]
    Limit,
}

const CAPTURE_LIMIT: usize = 16 * 1024 * 1024;

async fn load(path: Option<&Path>) -> String {
    match path {
        Some(path) => tokio::fs::read(path)
            .await
            .map(|bytes| text::decode_utf8(&bytes).into_owned())
            .unwrap_or_default(),
        None => String::new(),
    }
}

/// The overview of a process's output, or one page of its lines.
pub async fn process_output(input: ProcessOutput) -> Result<ProjectedText, ProcessOutputError> {
    let exit = input.exit_code.map(|code| code as f64);
    let status = input.status.as_deref().filter(|s| !s.is_empty());
    let footer = (status.is_some() || exit.is_some())
        .then(|| process_footer(exit, status, None, false, None));
    let stdout = match input.stdout {
        Some(text) => text,
        None => load(input.stdout_file.as_deref()).await,
    };
    let stderr = match input.stderr {
        Some(text) => text,
        None => load(input.stderr_file.as_deref()).await,
    };
    let output = match input.output {
        Some(text) => text,
        None if input.combined_file.is_some() => load(input.combined_file.as_deref()).await,
        None => [stdout.as_str(), stderr.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
    };
    let without_newline = output
        .strip_suffix("\r\n")
        .or_else(|| output.strip_suffix('\n'))
        .unwrap_or(&output);
    let truncated =
        input.capture_truncated || output.len().max(stdout.len() + stderr.len()) >= CAPTURE_LIMIT;
    let capture = if truncated {
        "Capture truncated at 16 MiB."
    } else {
        ""
    };
    let path = |p: &Option<PathBuf>| p.as_ref().map(|p| p.to_string_lossy().into_owned());
    let (combined, stdout_path, stderr_path) = (
        path(&input.combined_file),
        path(&input.stdout_file),
        path(&input.stderr_file),
    );
    if let Some(page) = input.page {
        let lines = if output.is_empty() {
            Vec::new()
        } else {
            split_lines(without_newline)
        };
        let file = combined.or(stdout_path).or(stderr_path);
        let status = footer.unwrap_or_else(|| "running".to_owned());
        let text = line_page(&lines, page, &status, file.as_deref(), capture)?;
        return Ok(ProjectedText {
            text,
            snapshot: None,
        });
    }
    let process_status = footer.unwrap_or_else(|| "Process output.".to_owned());
    let join = |parts: &[&str]| {
        parts
            .iter()
            .filter(|p| !p.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("\n")
    };
    let recovery = |path: Option<String>, text: &str| {
        path.map(|path| RecoveryText {
            path,
            bytes: text.len() as u64,
        })
    };
    Ok(process_text(ProcessTextInput {
        header: &join(&[&process_status, capture]),
        inline: &join(&[without_newline, capture, &process_status]),
        output: &output,
        combined: recovery(combined, &output),
        stdout: recovery(stdout_path, &stdout),
        stderr: recovery(stderr_path, &stderr),
        profile: AgentResultProfileId::ProcessOutput,
    }))
}

fn line_page(
    lines: &[&str],
    page: Page,
    status: &str,
    file: Option<&str>,
    capture: &str,
) -> Result<String, ProcessOutputError> {
    let limit = page.limit.unwrap_or(100);
    if page.offset.is_some_and(|offset| offset < 0) {
        return Err(ProcessOutputError::Offset);
    }
    if !(1..=500).contains(&limit) {
        return Err(ProcessOutputError::Limit);
    }
    let (limit, total) = (limit as usize, lines.len());
    let offset = page.offset.map(|offset| offset as usize);
    let mut from = total.min(offset.unwrap_or_else(|| total.saturating_sub(limit)));
    // Pages stay within the overflow budget so lifecycle text around them still fits inline.
    let budget = profiles::overflow(AgentResultProfileId::ProcessOutput);
    // Reserve the header, continuation, locator and capture notice within the same budget.
    let mut bytes = format!(
        "Lines {}-{total} of {total} ({status}). Earlier: {{\"offset\":{from}}}\nFile: {}\n{capture}\n",
        from + 1,
        file.unwrap_or_default()
    )
    .len();
    let requested = &lines[from..total.min(from + limit)];
    let mut selected: Vec<String> = Vec::new();
    for index in 0..requested.len() {
        // Without an offset the newest lines are taken first.
        let line = match offset {
            None => requested[requested.len() - 1 - index],
            Some(_) => requested[index],
        };
        let cut = shorten(line, 2000);
        let size = cut.len() + 1;
        if selected.len() >= budget.max_lines || bytes + size > budget.max_bytes {
            break;
        }
        selected.push(cut);
        bytes += size;
    }
    if offset.is_none() {
        selected.reverse();
        from = total - selected.len();
    }
    let next = from + selected.len();
    let reduced =
        from != 0 || next < total || selected.iter().zip(&lines[from..]).any(|(a, b)| a != b);
    // Next/Earlier only for cuts the tool made, not the caller's own window.
    let tool_cut = page.limit.is_none() || selected.len() < requested.len();
    let hint = if tool_cut && offset.is_none() && from > 0 {
        format!(" Earlier: {{\"offset\":{}}}", from.saturating_sub(limit))
    } else if tool_cut && offset.is_some() && next < total {
        format!(" Next: {{\"offset\":{next}}}")
    } else {
        String::new()
    };
    let range = if selected.is_empty() {
        "Lines 0".to_owned()
    } else {
        format!("Lines {}-{next}", from + 1)
    };
    let mut text = selected;
    text.push(format!("{range} of {total} ({status}).{hint}"));
    if reduced && let Some(file) = file {
        text.push(format!("File: {file}"));
    }
    if !capture.is_empty() {
        text.push(capture.to_owned());
    }
    Ok(text.join("\n"))
}
