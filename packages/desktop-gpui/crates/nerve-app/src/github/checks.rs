//! Check runs: outcomes, display groups and summaries. A port of the web's
//! `github-pr-checks.ts`.

use chrono::DateTime;
use nerve_client::contracts::{GithubChecksSummary, GithubChecksSummaryRunsItem as Run};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    Pending,
}

/// Buckets one check run state (lowercased by the parser).
pub fn outcome(status: &str) -> Outcome {
    match status.to_lowercase().as_str() {
        "success" | "neutral" | "skipped" | "completed" => Outcome::Passed,
        "failure" | "error" | "cancelled" | "timed_out" | "action_required" => Outcome::Failed,
        _ => Outcome::Pending,
    }
}

/// Whether any check is still running or queued. Independent of `status`,
/// where a failure outranks pending.
pub fn running(checks: &GithubChecksSummary) -> bool {
    checks.pending > 0
}

/// One-line count breakdown, e.g. "1 failing, 6 running, 5 passed".
pub fn breakdown(checks: &GithubChecksSummary) -> String {
    let mut parts = Vec::new();
    if checks.failed > 0 {
        parts.push(format!("{} failing", checks.failed));
    }
    if checks.pending > 0 {
        parts.push(format!("{} running", checks.pending));
    }
    if checks.passed > 0 {
        parts.push(format!("{} passed", checks.passed));
    }
    parts.join(", ")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Failed,
    Running,
    Queued,
    Passed,
    Skipped,
}

pub const GROUP_ORDER: [Group; 5] = [
    Group::Failed,
    Group::Running,
    Group::Queued,
    Group::Passed,
    Group::Skipped,
];

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Failed => "Failing",
            Group::Running => "Running",
            Group::Queued => "Queued",
            Group::Passed => "Passed",
            Group::Skipped => "Skipped",
        }
    }

    fn index(self) -> usize {
        GROUP_ORDER.iter().position(|g| *g == self).unwrap_or(0)
    }
}

/// Display bucket of one run.
pub fn group(run: &Run) -> Group {
    let state = run.status.to_lowercase();
    if state == "skipped" {
        return Group::Skipped;
    }
    match outcome(&state) {
        Outcome::Failed => Group::Failed,
        Outcome::Passed => Group::Passed,
        Outcome::Pending if state == "in_progress" => Group::Running,
        Outcome::Pending => Group::Queued,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub total: usize,
    pub counts: [usize; 5],
    /// Everything that is neither running nor queued.
    pub complete: usize,
    /// Required checks that have not passed.
    pub required_not_passing: usize,
    pub headline: String,
}

impl Summary {
    pub fn count(&self, group: Group) -> usize {
        self.counts[group.index()]
    }

    pub fn waiting(&self) -> usize {
        self.count(Group::Running) + self.count(Group::Queued)
    }
}

pub fn summarize(runs: &[Run]) -> Summary {
    let mut counts = [0usize; 5];
    let mut required_not_passing = 0;
    for run in runs {
        let g = group(run);
        counts[g.index()] += 1;
        if run.required == Some(true) && g != Group::Passed {
            required_not_passing += 1;
        }
    }
    let waiting = counts[Group::Running.index()] + counts[Group::Queued.index()];
    let failed = counts[Group::Failed.index()];
    let noun = |n: usize| if n == 1 { "check" } else { "checks" };
    let headline = if runs.is_empty() {
        "No checks reported".to_string()
    } else if failed > 0 {
        format!("{failed} {} failing", noun(failed))
    } else if waiting > 0 {
        format!("{waiting} {} running", noun(waiting))
    } else {
        "All checks passed".to_string()
    };
    Summary {
        total: runs.len(),
        counts,
        complete: runs.len() - waiting,
        required_not_passing,
        headline,
    }
}

/// Seconds a run took, or has been running; `None` when it never started.
pub fn run_seconds(run: &Run, now_ms: i64) -> Option<i64> {
    let started = DateTime::parse_from_rfc3339(run.started_at.as_deref()?).ok()?;
    let end = run
        .completed_at
        .as_deref()
        .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
        .map_or(now_ms, |t| t.timestamp_millis());
    Some(
        ((end - started.timestamp_millis()) as f64 / 1000.)
            .round()
            .max(0.) as i64,
    )
}

pub fn format_duration(seconds: i64) -> String {
    if seconds < 60 {
        return format!("{seconds}s");
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{minutes}m {:02}s", seconds % 60);
    }
    format!("{}h {:02}m", minutes / 60, minutes % 60)
}

#[cfg(test)]
#[path = "tests/checks.rs"]
mod tests;
