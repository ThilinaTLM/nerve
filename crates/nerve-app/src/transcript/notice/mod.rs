//! The notice cards of the transcript (run status, background tasks,
//! sub-agent and system events, compaction), as presentation data. Ported
//! from the web's `presentation/transcript/notice/*` so the views only draw
//! what they are given; no GPUI here.

mod check_in;
mod compaction;
mod failure;
mod run_status;
mod system;
mod task;

pub use check_in::{CHECK_IN_PRODUCER, check_in_notice};
pub use compaction::{compaction_event, compaction_operation};
pub use failure::{FailureCategory, NormalizedFailure, normalize_run_failure};
pub use run_status::{RunNotice, RunNoticeState, run_status_notice};
pub use system::{fork_notice, system_notice};
#[cfg(test)]
use task::launch_output_preview;
pub use task::{TaskNotice, task_notice};

/// The status colours a card can take (`StatusTone` on the web).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeTone {
    Neutral,
    Info,
    Success,
    Warning,
    Destructive,
}

/// Leading glyph of the card header (`CardGlyph` on the web). Notices own the
/// bell family; tool calls own the circled one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeGlyph {
    Bell,
    BellDot,
    BellRing,
    Compaction,
    Subagent,
    Branch,
    CheckIn,
    System,
}

/// The kind of event behind a notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Task,
    Launch,
    Run,
    Compaction,
    Subagent,
    Fork,
    CheckIn,
    System,
}

/// A small fact in the card's header or footer.
#[derive(Clone, Debug, PartialEq)]
pub struct NoticeChip {
    pub text: String,
    /// `None` is the default muted chip.
    pub tone: Option<NoticeTone>,
    pub mono: bool,
}

impl NoticeChip {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone: None,
            mono: false,
        }
    }

    pub fn toned(text: impl Into<String>, tone: NoticeTone) -> Self {
        Self {
            text: text.into(),
            tone: Some(tone),
            mono: false,
        }
    }

    pub fn mono(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone: None,
            mono: true,
        }
    }
}

/// What a card's footer action does; the view maps it to the app.
#[derive(Clone, Debug, PartialEq)]
pub enum NoticeActionKind {
    /// Opens another conversation (a fork's source).
    OpenConversation(String),
    /// Opens a file (a sub-agent's full report).
    OpenFile(String),
    /// Opens a background task or launch run.
    OpenTask(String),
    /// Cancels a pending compaction request.
    CancelCompaction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoticeAction {
    pub kind: NoticeActionKind,
    pub label: String,
    pub aria_label: String,
}

/// One block of a card's body.
#[derive(Clone, Debug, PartialEq)]
pub struct NoticeSection {
    /// Accessible name ("Task command", "Launch output", …).
    pub label: &'static str,
    pub text: String,
    /// `bash`, `markdown`, or none for plain output.
    pub language: Option<&'static str>,
    /// Show the last lines (live output and logs) rather than the first.
    pub tail: bool,
    /// Terminal output: ANSI sequences apply.
    pub terminal: bool,
    /// Still being written: a caret follows the text.
    pub live: bool,
}

impl NoticeSection {
    pub fn new(label: &'static str, text: impl Into<String>) -> Self {
        Self {
            label,
            text: text.into(),
            language: None,
            tail: false,
            terminal: false,
            live: false,
        }
    }
}

/// Full content behind a collapsed body, opened from "View details".
#[derive(Clone, Debug, PartialEq)]
pub struct NoticeDetails {
    pub title: String,
    pub description: Option<String>,
    pub text: String,
    pub language: Option<&'static str>,
}

/// A transcript notice (`TranscriptNoticeModel` on the web).
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub tone: NoticeTone,
    pub glyph: NoticeGlyph,
    /// Spin the glyph while the event is in flight.
    pub busy: bool,
    /// The snake-case event name in the title slot (`task_completed`).
    pub badge: String,
    /// Muted argument beside the badge: task name, reason, failure kind.
    pub arg: Option<String>,
    /// Accessible description of the event.
    pub status_label: String,
    /// A muted sentence in the body.
    pub summary: Option<String>,
    /// Failure text for the error surface.
    pub error: Option<String>,
    pub chips: Vec<NoticeChip>,
    /// At most one passive footer action; `View details` is separate.
    pub action: Option<NoticeAction>,
    pub sections: Vec<NoticeSection>,
    pub details: Option<NoticeDetails>,
}

impl Notice {
    fn new(
        kind: NoticeKind,
        tone: NoticeTone,
        glyph: NoticeGlyph,
        badge: impl Into<String>,
        status_label: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            tone,
            glyph,
            busy: false,
            badge: badge.into(),
            arg: None,
            status_label: status_label.into(),
            summary: None,
            error: None,
            chips: Vec::new(),
            action: None,
            sections: Vec::new(),
            details: None,
        }
    }
}

/// Lines shown in a collapsed body (`COLLAPSED_LINES`).
pub const COLLAPSED_LINES: usize = 6;

/// `splitLogicalLines`: a final line feed does not start another line.
pub fn logical_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.strip_suffix('\n')
        .unwrap_or(text)
        .split('\n')
        .collect()
}

pub fn count_logical_lines(text: &str) -> usize {
    logical_lines(text).len()
}

/// `1 line`, `8 lines`.
pub fn plural(count: usize, singular: &str) -> String {
    format!("{count} {singular}{}", if count == 1 { "" } else { "s" })
}

/// Token counts as the web shows them: `950`, `1.5k`, `12k`, `1.2M`.
pub fn format_tokens(count: u64) -> String {
    const UNITS: [(u64, &str); 4] = [
        (1_000_000_000_000, "T"),
        (1_000_000_000, "B"),
        (1_000_000, "M"),
        (1_000, "k"),
    ];
    if count < 1000 {
        return count.to_string();
    }
    let (unit, suffix) = UNITS
        .iter()
        .find(|(unit, _)| count >= *unit)
        .copied()
        .expect("count is at least 1000");
    let value = count as f64 / unit as f64;
    // One decimal below ten units, whole numbers above; a rounded 10 stays
    // whole, as `toFixed` and `Math.round` do in the web's thresholds.
    if value < 10.0 {
        format!("{value:.1}{suffix}")
    } else {
        format!("{}{suffix}", value.round() as u64)
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
