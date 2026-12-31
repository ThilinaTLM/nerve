//! What `release cut` and `release watch` print while a workflow run goes on:
//! a line when a job starts or ends, and a summary every few minutes.

use std::collections::HashMap;

use serde_json::Value;

/// Seconds between two summaries.
const SUMMARY_EVERY: i64 = 300;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Queued,
    Running,
    Passed,
    Failed,
    Skipped,
}

/// A job of a run. Times are Unix seconds.
#[derive(Debug, Clone)]
pub struct Job {
    pub id: u64,
    pub name: String,
    pub phase: Phase,
    pub created: i64,
    pub started: i64,
    pub ended: i64,
}

impl Job {
    /// The `--jq` filter whose lines `parse` reads.
    pub const FILTER: &str = ".jobs[] | {id, name, status, conclusion, \
        created: (.created_at | fromdateiso8601), \
        started: ((.started_at // .created_at) | fromdateiso8601), \
        ended: ((.completed_at // .created_at) | fromdateiso8601)}";

    pub fn parse(line: &str) -> Result<Self, String> {
        let job: Value = serde_json::from_str(line).map_err(|e| format!("job `{line}`: {e}"))?;
        let phase = match (job["status"].as_str(), job["conclusion"].as_str()) {
            (Some("completed"), Some("success" | "neutral")) => Phase::Passed,
            (Some("completed"), Some("skipped")) => Phase::Skipped,
            (Some("completed"), _) => Phase::Failed,
            (Some("in_progress"), _) => Phase::Running,
            _ => Phase::Queued,
        };
        let time = |key: &str| job[key].as_i64().unwrap_or(0);
        Ok(Self {
            id: job["id"].as_u64().ok_or("a job without an ID")?,
            name: job["name"].as_str().unwrap_or("").to_owned(),
            phase,
            created: time("created"),
            started: time("started"),
            ended: time("ended"),
        })
    }

    fn seconds(&self) -> i64 {
        (self.ended - self.started).max(0)
    }
}

/// Turns what GitHub says at each poll into the lines to print.
pub struct Progress {
    run_started: i64,
    /// The jobs of the last successful run of the workflow.
    reference: Vec<Job>,
    seen: HashMap<String, Phase>,
    last_summary: Option<(i64, usize)>,
}

impl Progress {
    pub fn new(run_started: i64, reference: Vec<Job>) -> Self {
        Self {
            run_started,
            reference,
            seen: HashMap::new(),
            last_summary: None,
        }
    }

    /// Puts the age of the run before a line.
    pub fn stamp(&self, now: i64, line: &str) -> String {
        format!("[{:>6}] {line}", duration(now - self.run_started))
    }

    /// The lines for this poll; often none.
    pub fn update(&mut self, now: i64, jobs: &[Job]) -> Vec<String> {
        let mut lines = Vec::new();
        // A watch may join late: the first summary covers what happened before.
        let joined = self.last_summary.is_some();
        for job in jobs {
            let before = self.seen.insert(job.name.clone(), job.phase);
            if before == Some(job.phase) || !joined {
                continue;
            }
            let line = match job.phase {
                Phase::Running => format!("started  {}{}", job.name, self.usual(job)),
                Phase::Passed => format!("passed   {} in {}", job.name, duration(job.seconds())),
                Phase::Failed => format!("FAILED   {}", job.name),
                Phase::Queued | Phase::Skipped => continue,
            };
            lines.push(self.stamp(now, &line));
        }
        if self
            .last_summary
            .is_none_or(|(at, _)| now - at >= SUMMARY_EVERY)
        {
            lines.extend(self.summary(now, jobs));
        }
        lines
    }

    fn usual(&self, job: &Job) -> String {
        self.reference
            .iter()
            .find(|other| other.name == job.name)
            .map(|other| format!(" (last time: {})", duration(other.seconds())))
            .unwrap_or_default()
    }

    fn summary(&mut self, now: i64, jobs: &[Job]) -> Vec<String> {
        let of = |phase| jobs.iter().filter(move |job| job.phase == phase);
        let passed = of(Phase::Passed).count();
        let failed = of(Phase::Failed).count();
        // GitHub lists a job only when the jobs it needs have ended.
        let unlisted = self
            .reference
            .iter()
            .filter(|other| jobs.iter().all(|job| job.name != other.name))
            .count();
        let total = jobs.len() - of(Phase::Skipped).count() + unlisted;
        let mut line = format!("progress: {passed} of {total} jobs passed");
        if let Some((_, before)) = self.last_summary
            && passed > before
        {
            line += &format!(" (+{})", passed - before);
        }
        line += &format!(
            ", {} running, {} waiting for a runner, {failed} failed",
            of(Phase::Running).count(),
            of(Phase::Queued).count(),
        );
        if failed == 0
            && let Some(left) = time_left(now, jobs, &self.reference)
        {
            line += &format!("; about {} left", duration(left));
        }
        self.last_summary = Some((now, passed));

        let mut lines = vec![self.stamp(now, &line)];
        for job in of(Phase::Running) {
            let age = duration(now - job.started);
            lines.push(format!(
                "           running  {} for {age}{}",
                job.name,
                self.usual(job)
            ));
        }
        for job in of(Phase::Queued) {
            let age = duration(now - job.created);
            lines.push(format!("           waiting  {} for {age}", job.name));
        }
        for job in of(Phase::Failed) {
            lines.push(format!("           failed   {}", job.name));
        }
        lines
    }
}

/// Seconds until the last job ends if every job takes as long as in
/// `reference`. A job is taken to wait for the one that ended last before it
/// started there, so jobs side by side are not added up. None without a
/// reference; a wait for a runner is not foreseen.
fn time_left(now: i64, jobs: &[Job], reference: &[Job]) -> Option<i64> {
    let mut order: Vec<&Job> = reference.iter().collect();
    order.sort_by_key(|job| job.started);
    // End in the reference, and expected end now.
    let mut ends: Vec<(i64, i64)> = Vec::new();
    for other in order {
        let usual = other.seconds();
        let end = match jobs.iter().find(|job| job.name == other.name) {
            Some(job) => match job.phase {
                Phase::Running => (job.started + usual).max(now),
                Phase::Queued => now + usual,
                Phase::Passed | Phase::Failed | Phase::Skipped => job.ended,
            },
            None => {
                let needed = ends
                    .iter()
                    .filter(|(ended, _)| *ended <= other.started)
                    .max_by_key(|(ended, _)| *ended)
                    .map_or(now, |(_, expected)| *expected);
                needed.max(now) + usual
            }
        };
        ends.push((other.ended, end));
    }
    ends.iter().map(|(_, end)| (end - now).max(0)).max()
}

pub fn duration(seconds: i64) -> String {
    match seconds.max(0) {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m", s / 60),
        s => format!("{}h {:02}m", s / 3600, s % 3600 / 60),
    }
}

#[cfg(test)]
#[path = "tests/progress.rs"]
mod tests;
