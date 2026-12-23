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
        "failure" | "error" | "cancelled" | "timed_out" | "action_required" | "startup_failure" => {
            Outcome::Failed
        }
        _ => Outcome::Pending,
    }
}

/// Checks that have not finished, as (running, queued): a queued one has no
/// runner yet. Independent of `status`, where a failure outranks pending.
pub fn unfinished(checks: &GithubChecksSummary) -> (u64, u64) {
    let queued = checks
        .runs
        .iter()
        .filter(|run| group(run) == Group::Queued)
        .count() as u64;
    (checks.pending.saturating_sub(queued), queued)
}

/// One-line count breakdown, e.g. "1 failing, 6 running, 2 queued, 5 passed".
pub fn breakdown(checks: &GithubChecksSummary) -> String {
    let mut parts = Vec::new();
    let (running, queued) = unfinished(checks);
    if checks.failed > 0 {
        parts.push(format!("{} failing", checks.failed));
    }
    if running > 0 {
        parts.push(format!("{running} running"));
    }
    if queued > 0 {
        parts.push(format!("{queued} queued"));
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

/// The runs with their bucket, in [`GROUP_ORDER`] (failing first).
pub fn by_group(runs: &[Run]) -> Vec<(Group, &Run)> {
    let mut runs: Vec<_> = runs.iter().map(|run| (group(run), run)).collect();
    runs.sort_by_key(|(group, _)| group.index());
    runs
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

    /// The group that says how the whole set stands: the first in
    /// [`GROUP_ORDER`] with a run, so a failure outranks running checks.
    pub fn lead(&self) -> Option<Group> {
        GROUP_ORDER.into_iter().find(|g| self.count(*g) > 0)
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
        let state = if counts[Group::Running.index()] > 0 {
            "running"
        } else {
            "queued"
        };
        format!("{waiting} {} {state}", noun(waiting))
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
