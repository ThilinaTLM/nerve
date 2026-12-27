//! The log of an upgrade: its steps with their durations, and how far a long one is.

use std::time::{Duration, Instant};

use super::MigrationProgress;

const TARGET: &str = "nerve_storage::migrator";
const REPORT_EVERY: Duration = Duration::from_secs(5);
/// How the migrator starts each of its own lines.
const PREFIX: &str = "[storage migration] ";

struct Step {
    id: String,
    started: Instant,
    reported: Instant,
}

/// Turns the progress of the migrator into log events.
#[derive(Default)]
pub(super) struct ProgressLog {
    upgrade: Option<Instant>,
    step: Option<Step>,
}

impl ProgressLog {
    pub fn progress(&mut self, now: Instant, progress: &MigrationProgress) {
        if self.step.as_ref().is_none_or(|s| s.id != progress.step) {
            self.end_step(now);
            self.upgrade.get_or_insert(now);
            tracing::info!(target: TARGET, step = progress.step, "{}", progress.description);
            self.step = Some(Step {
                id: progress.step.clone(),
                started: now,
                reported: now,
            });
        }
        if let (Some(step), Some(done), Some(total)) =
            (&mut self.step, progress.done, progress.total)
            && now.duration_since(step.reported) >= REPORT_EVERY
        {
            step.reported = now;
            tracing::info!(target: TARGET, step = step.id, "{done} of {total}");
        }
    }

    /// Every step succeeded.
    pub fn finish(&mut self, now: Instant) {
        self.end_step(now);
        if let Some(started) = self.upgrade.take() {
            let duration_ms = now.duration_since(started).as_millis() as u64;
            tracing::info!(target: TARGET, duration_ms, "storage upgrade finished");
        }
    }

    fn end_step(&mut self, now: Instant) {
        if let Some(step) = self.step.take() {
            let duration_ms = now.duration_since(step.started).as_millis() as u64;
            tracing::info!(target: TARGET, step = step.id, duration_ms, "migration step finished");
        }
    }
}

/// A `log` line of the migrator that neither its progress nor its result says.
pub(super) fn notice(line: &str) -> Option<&str> {
    let line = line.strip_prefix(PREFIX).unwrap_or(line);
    // Lines about a step start with its number. The caller reports a failure.
    let known = line.starts_with(|first: char| first.is_ascii_digit())
        || ["Starting; ", "Complete in ", "Failed: "]
            .iter()
            .any(|start| line.starts_with(start));
    (!known).then_some(line)
}

/// A line of the child's stderr, unless it is one of its `log` lines. Those are read from
/// the protocol, because stderr is held back while the migrating thread is busy.
pub(super) fn stray(line: &str) -> Option<&str> {
    (!line.starts_with(PREFIX) && !line.trim().is_empty()).then_some(line)
}

#[cfg(test)]
#[path = "tests/progress.rs"]
mod tests;
