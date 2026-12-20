//! Monitor demand: the folders the daemon watches, within its cap, and the
//! status text for a monitor that is off, degraded or partial. Ported from
//! the web's `file-panel-status.ts` and `workspace-monitor-demand.ts`.

use std::collections::VecDeque;

/// The daemon's cap on watched folders per client
/// (`FILESYSTEM_PROJECT_MONITOR_MAX_DIRECTORIES`).
pub const MAX_MONITORED_DIRECTORIES: usize = 512;

#[derive(Debug, PartialEq, Eq)]
pub struct Limited {
    pub directories: Vec<String>,
    /// How many folders were wanted before the cap.
    pub requested: usize,
}

/// Keeps `directories` within `max`: the root is always kept, then the most
/// recently expanded folders (the input is in expansion order), so the
/// folders the user just opened stay live.
pub fn limit_monitored_directories(directories: &[String], max: usize) -> Limited {
    let mut unique: Vec<String> = Vec::with_capacity(directories.len());
    for d in directories {
        if !unique.contains(d) {
            unique.push(d.clone());
        }
    }
    let requested = unique.len();
    if requested <= max {
        return Limited {
            directories: unique,
            requested,
        };
    }
    let nested: Vec<String> = unique.into_iter().filter(|p| !p.is_empty()).collect();
    let keep = max.saturating_sub(1);
    let mut kept = vec![String::new()];
    kept.extend_from_slice(&nested[nested.len().saturating_sub(keep)..]);
    Limited {
        directories: kept,
        requested,
    }
}

/// The user-facing problem with the monitor, or `None` when live updates are
/// healthy.
pub fn describe_monitor_state(
    active: bool,
    degraded: bool,
    requested: usize,
    delivered: usize,
) -> Option<String> {
    if !active {
        return Some("Live file updates are off. Use Refresh to see changes.".into());
    }
    if degraded {
        return Some(
            "Live file updates are degraded. Some changes may need a manual refresh.".into(),
        );
    }
    (delivered < requested).then(|| {
        format!(
            "Live updates cover {delivered} of {requested} open folders. Collapse folders or use Refresh to see other changes."
        )
    })
}

pub fn describe_monitor_failure(error: &str) -> String {
    format!("Live file updates are unavailable ({error}). Use Refresh to see changes.")
}

/// One request to the daemon's monitor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MonitorJob {
    Sync {
        project_id: String,
        directories: Vec<String>,
    },
    Clear {
        project_id: String,
    },
}

impl MonitorJob {
    pub fn project_id(&self) -> &str {
        match self {
            MonitorJob::Sync { project_id, .. } | MonitorJob::Clear { project_id } => project_id,
        }
    }
}

/// Serializes monitor requests, one at a time in demand order. A newer
/// demand for a project replaces its pending one (the web's revision
/// check), so a burst of expansions sends only the latest folder list.
#[derive(Default)]
pub struct MonitorQueue {
    pending: VecDeque<MonitorJob>,
    busy: bool,
}

impl MonitorQueue {
    pub fn demand(&mut self, job: MonitorJob) {
        match self
            .pending
            .iter_mut()
            .find(|p| p.project_id() == job.project_id())
        {
            Some(slot) => *slot = job,
            None => self.pending.push_back(job),
        }
    }

    /// The next request to send, unless one is in flight. Call
    /// [`MonitorQueue::finish`] when it settles.
    pub fn take(&mut self) -> Option<MonitorJob> {
        if self.busy {
            return None;
        }
        let job = self.pending.pop_front()?;
        self.busy = true;
        Some(job)
    }

    pub fn finish(&mut self) {
        self.busy = false;
    }

    /// Whether `project_id` has a request waiting (the reply to one in
    /// flight is then outdated).
    pub fn has_pending(&self, project_id: &str) -> bool {
        self.pending.iter().any(|p| p.project_id() == project_id)
    }
}

#[cfg(test)]
#[path = "tests/monitor.rs"]
mod tests;
