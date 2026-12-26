//! How a background command's state reads in a tab and in the pane header:
//! the web's `AsyncBashStatusIcon` and `asyncBashDuration`.

use chrono::{DateTime, Utc};
use gpui::{AnyElement, IntoElement};
use nerve_client::contracts::{AsyncBash, AsyncBashStatus};
use nerve_ui::prelude::*;

/// The command's status glyph, as in the activity island, tabs and header.
pub fn status_glyph(status: AsyncBashStatus) -> AnyElement {
    let icon = |name: IconName, color: TextColor| {
        Icon::new(name)
            .size(IconSize::XSmall)
            .color(color)
            .into_any_element()
    };
    match status {
        AsyncBashStatus::Running => Icon::new(IconName::Terminal)
            .size(IconSize::XSmall)
            .color(Tone::Info)
            .pulse(true)
            .into_any_element(),
        AsyncBashStatus::Completed => icon(IconName::CircleCheck, Tone::Success.into()),
        AsyncBashStatus::Failed => icon(IconName::CircleX, Tone::Destructive.into()),
        AsyncBashStatus::TimedOut => icon(IconName::ClockAlert, Tone::Warning.into()),
        AsyncBashStatus::Cancelled => icon(IconName::CircleOff, TextColor::Muted),
        AsyncBashStatus::Lost => icon(IconName::CircleQuestionMark, Tone::Warning.into()),
    }
}

/// The run's duration: until now while it runs, fixed when it ends. Missing
/// or malformed timestamps read as "Unknown duration", as on the web.
pub fn duration_label(bash: &AsyncBash, now: DateTime<Utc>) -> String {
    let Ok(start) = DateTime::parse_from_rfc3339(&bash.started_at) else {
        return "Unknown duration".to_string();
    };
    let start = start.with_timezone(&Utc);
    let end = if bash.status == AsyncBashStatus::Running {
        now
    } else {
        match bash.finished_at.as_deref() {
            Some(finished) => match DateTime::parse_from_rfc3339(finished) {
                Ok(finished) => finished.with_timezone(&Utc),
                Err(_) => return "Unknown duration".to_string(),
            },
            None => return "Unknown duration".to_string(),
        }
    };
    if end < start {
        return "Unknown duration".to_string();
    }
    format!("{}s", (end - start).num_milliseconds() / 1000)
}

/// The exit code readout, when the run has exited.
pub fn exit_label(bash: &AsyncBash) -> Option<String> {
    bash.exit_code.map(|code| format!("exit {code}"))
}

#[cfg(test)]
#[path = "tests/status.rs"]
mod tests;
