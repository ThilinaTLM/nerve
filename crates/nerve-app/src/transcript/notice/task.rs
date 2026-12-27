//! Background task and launch notices (`task-result-notice.ts`).

use super::{
    Notice, NoticeAction, NoticeActionKind, NoticeChip, NoticeDetails, NoticeGlyph, NoticeKind,
    NoticeSection, NoticeTone,
};

/// What a stored `task_result` event says (`TaskResultNotice`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskNotice {
    /// A launch run rather than a background command.
    pub launch: bool,
    pub task_id: Option<String>,
    pub task_name: Option<String>,
    /// `completed`, `failed`, `cancelled`, `timed_out`, `interrupted`.
    pub event: Option<String>,
    pub status: Option<String>,
    pub exit_code: Option<i64>,
    pub signal: Option<String>,
    pub command_preview: Option<String>,
    pub command: Option<String>,
    pub output: Option<String>,
}

struct Vocabulary {
    tone: NoticeTone,
    glyph: NoticeGlyph,
    event: &'static str,
    /// Task statuses this event already says through its name.
    implied: &'static [&'static str],
}

/// The tone comes from the event, not from the status: a finished task is
/// muted in panels, which would be wrong for a one-shot completion notice.
fn vocabulary(notice: &TaskNotice) -> Vocabulary {
    let v = |tone, glyph, event, implied| Vocabulary {
        tone,
        glyph,
        event,
        implied,
    };
    match notice.event.as_deref() {
        Some("ready") => v(
            NoticeTone::Info,
            NoticeGlyph::BellRing,
            "ready",
            &["ready", "running"],
        ),
        Some("completed") if notice.exit_code.is_some_and(|code| code != 0) => v(
            NoticeTone::Destructive,
            NoticeGlyph::BellDot,
            "exited",
            &["completed", "exited", "stopped", "failed"],
        ),
        Some("completed") => v(
            NoticeTone::Success,
            NoticeGlyph::Bell,
            "completed",
            &["completed", "exited", "stopped"],
        ),
        Some("failed") => v(
            NoticeTone::Destructive,
            NoticeGlyph::BellDot,
            "failed",
            &["failed"],
        ),
        Some("timed_out" | "ready_timeout") => v(
            NoticeTone::Destructive,
            NoticeGlyph::BellDot,
            "timed_out",
            &["timed_out", "running", "ready"],
        ),
        Some("interrupted") => v(
            NoticeTone::Warning,
            NoticeGlyph::BellDot,
            "interrupted",
            &["interrupted"],
        ),
        Some("cancelled") => v(
            NoticeTone::Warning,
            NoticeGlyph::BellDot,
            "cancelled",
            &["cancelled", "stopped", "aborted"],
        ),
        _ => v(NoticeTone::Neutral, NoticeGlyph::Bell, "update", &[]),
    }
}

/// `taskTone`: status colours for lists and chips.
fn task_tone(status: &str) -> NoticeTone {
    match status {
        "running" | "ready" => NoticeTone::Success,
        "starting" | "stopping" => NoticeTone::Warning,
        "failed" | "timed_out" => NoticeTone::Destructive,
        _ => NoticeTone::Neutral,
    }
}

/// A launch's combined log without its `[stdout]` / `[stderr]` markers.
pub fn launch_output_preview(output: &str) -> String {
    output
        .split('\n')
        .filter(|line| !matches!(*line, "[stdout]" | "[stderr]"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn trimmed(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim)
}

pub fn task_notice(notice: &TaskNotice) -> Notice {
    let vocabulary = vocabulary(notice);
    let launch = notice.launch;
    let noun = if launch { "launch" } else { "task" };
    let event_words = vocabulary.event.replace('_', " ");
    let spoken = format!("{noun} {event_words}");
    let name = notice.task_name.as_deref().filter(|n| !n.is_empty());
    let command = trimmed(&notice.command).filter(|c| !c.is_empty());
    let preview = trimmed(&notice.command_preview).filter(|c| !c.is_empty());
    let multiline = command.is_some_and(|c| c.contains('\n'));
    let inline = if multiline { None } else { preview.or(command) };

    let mut chips = Vec::new();
    if let Some(code) = notice.exit_code {
        // A clean exit is expected, so only a failure takes colour.
        chips.push(if code == 0 {
            NoticeChip::new(format!("exit {code}"))
        } else {
            NoticeChip::toned(format!("exit {code}"), NoticeTone::Destructive)
        });
    } else if let Some(signal) = notice.signal.as_deref().filter(|s| !s.is_empty()) {
        chips.push(NoticeChip::toned(
            format!("signal {signal}"),
            NoticeTone::Warning,
        ));
    }
    // The raw status only shows when the name does not already say it.
    if let Some(status) = notice.status.as_deref().filter(|s| !s.is_empty())
        && !vocabulary.implied.contains(&status)
    {
        chips.push(NoticeChip::toned(status, task_tone(status)));
    }
    if launch && let (Some(_), Some(inline)) = (name, inline) {
        chips.push(NoticeChip::mono(inline));
    }

    let arg = if launch {
        name.or(inline)
    } else {
        inline.or(name).or(command.map(|_| "background task"))
    };
    let label = if launch {
        let mut chars = spoken.chars();
        chars
            .next()
            .map(|c| c.to_uppercase().chain(chars).collect::<String>())
            .unwrap_or_default()
    } else {
        format!("Background {spoken}")
    };
    let task_id = notice.task_id.as_deref().filter(|id| !id.is_empty());

    let mut out = Notice::new(
        if launch {
            NoticeKind::Launch
        } else {
            NoticeKind::Task
        },
        vocabulary.tone,
        vocabulary.glyph,
        format!("{noun}_{}", vocabulary.event),
        match name {
            Some(name) => format!("{label}: {name}"),
            None => label,
        },
    );
    out.arg = arg.map(str::to_string);
    out.chips = chips;
    out.action = task_id.map(|id| NoticeAction {
        kind: NoticeActionKind::OpenTask(id.to_string()),
        label: if launch { "Open launch" } else { "Open task" }.to_string(),
        aria_label: format!("Open {noun} {}", name.unwrap_or(id)),
    });

    if multiline && let Some(command) = notice.command.as_deref().filter(|c| !c.trim().is_empty()) {
        let mut section = NoticeSection::new("Task command", command);
        section.language = Some("bash");
        out.sections.push(section);
    }
    let output = {
        let text = notice.output.as_deref().unwrap_or_default();
        let text = if launch {
            launch_output_preview(text)
        } else {
            text.to_string()
        };
        (!text.trim().is_empty()).then_some(text)
    };
    if let Some(text) = output {
        let mut section = NoticeSection::new(
            if launch {
                "Launch output"
            } else {
                "Task output"
            },
            text,
        );
        section.tail = true;
        section.terminal = true;
        out.sections.push(section);
        // The preview shows the last lines; the dialog holds what the agent got.
        if launch {
            out.details = Some(NoticeDetails {
                title: format!("{} details", out.badge),
                description: notice.task_name.clone(),
                text: notice.output.clone().unwrap_or_default(),
                language: None,
            });
        }
    }
    out
}
