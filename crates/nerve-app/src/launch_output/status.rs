//! How a run's status reads in a tab and in the pane header: a port of the
//! web's `LaunchStatusIcon`, plus the elapsed time and exit code facts.

use chrono::{DateTime, Utc};
use gpui::{AnyElement, IntoElement};
use nerve_ui::prelude::*;

use crate::launches::types::{LaunchRecord, LaunchStatus};

/// What the glyph of a status shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// Starting or stopping: work in progress.
    Spinner,
    Icon(IconName, Tone),
    /// A muted icon (finished quietly).
    Quiet(IconName),
}

pub fn glyph_of(status: LaunchStatus) -> Glyph {
    match status {
        LaunchStatus::Starting | LaunchStatus::Stopping => Glyph::Spinner,
        LaunchStatus::Running => Glyph::Icon(IconName::CirclePlay, Tone::Success),
        LaunchStatus::Ready => Glyph::Icon(IconName::CircleDot, Tone::Success),
        LaunchStatus::Completed => Glyph::Quiet(IconName::CircleCheck),
        LaunchStatus::Failed => Glyph::Icon(IconName::CircleX, Tone::Destructive),
        LaunchStatus::TimedOut => Glyph::Icon(IconName::CircleAlert, Tone::Destructive),
        LaunchStatus::Cancelled => Glyph::Quiet(IconName::CircleSlash),
        LaunchStatus::Unknown => Glyph::Quiet(IconName::Circle),
    }
}

/// The status glyph, as in the web's launch rows, tabs and run history.
pub fn status_glyph(status: LaunchStatus) -> AnyElement {
    match glyph_of(status) {
        Glyph::Spinner => Spinner::new().size(IconSize::XSmall).into_any_element(),
        Glyph::Icon(icon, tone) => Icon::new(icon)
            .size(IconSize::XSmall)
            .color(tone)
            .into_any_element(),
        Glyph::Quiet(icon) => Icon::new(icon)
            .size(IconSize::XSmall)
            .color(TextColor::Muted)
            .into_any_element(),
    }
}

/// How long the run has lived: until it finished, else until `now`.
pub fn elapsed_ms(run: &LaunchRecord, now: DateTime<Utc>) -> Option<i64> {
    let started = DateTime::parse_from_rfc3339(&run.started_at).ok()?;
    let end = match run
        .finished_at
        .as_deref()
        .filter(|_| !run.status.is_active())
    {
        Some(finished) => DateTime::parse_from_rfc3339(finished)
            .ok()?
            .with_timezone(&Utc),
        None => now,
    };
    Some(
        (end - started.with_timezone(&Utc))
            .num_milliseconds()
            .max(0),
    )
}

/// `42s`, `3:07`, `1:02:03`.
pub fn format_elapsed(ms: i64) -> String {
    let total = ms.max(0) / 1000;
    if total < 60 {
        return format!("{total}s");
    }
    let (minutes, seconds) = (total / 60, total % 60);
    if minutes < 60 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{}:{:02}:{seconds:02}", minutes / 60, minutes % 60)
    }
}

/// "Exit 1", "Killed by SIGKILL"; nothing while running or after a clean exit.
pub fn exit_label(run: &LaunchRecord) -> Option<String> {
    if run.status.is_active() {
        return None;
    }
    match (&run.signal, run.exit_code) {
        (Some(signal), _) => Some(format!("Killed by {signal}")),
        (None, Some(0)) | (None, None) => None,
        (None, Some(code)) => Some(format!("Exit {code}")),
    }
}

#[cfg(test)]
#[path = "tests/status.rs"]
mod tests;
