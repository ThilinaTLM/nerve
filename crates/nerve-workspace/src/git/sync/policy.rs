//! Scheduling and demand rules of the workspace store; no I/O, timers or
//! clocks. Times are milliseconds of the caller's clock.

/// Reads running at once across the daemon.
pub(crate) const CONCURRENCY: usize = 2;
/// Quiet time after the last change before a repository is read.
pub(crate) const DEBOUNCE_MS: u64 = 300;
/// A repository that keeps changing is still read this often.
pub(crate) const MAX_WAIT_MS: u64 = 2_000;
/// Slow poll of scopes the monitor cannot watch reliably.
pub(crate) const UNCERTAIN_POLL_MS: u64 = 30_000;
/// How often repositories and worktrees are looked for while visible.
pub(crate) const STRUCTURE_CHECK_MS: u64 = 60_000;

/// Served in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Priority {
    /// A finished mutation: the user waits for its effect.
    Mutation,
    /// A client has the repository's detail open.
    Detail,
    /// The last repository the user selected.
    Selected,
    /// Summaries of a visible project.
    Visible,
    /// "May select soon" warming.
    Hint,
}

/// What one connection wants of one project.
#[derive(Clone, Debug, Default)]
pub(crate) struct Demand {
    pub visible: bool,
    pub detail: Vec<String>,
    pub hint: Option<String>,
}

/// What all connections together want of one project.
#[derive(Debug, Default)]
pub(crate) struct ProjectDemand {
    pub visible: bool,
    /// In the order asked for.
    pub details: Vec<String>,
    pub hints: Vec<String>,
}

impl ProjectDemand {
    pub fn of<'a>(demands: impl Iterator<Item = &'a Demand>) -> Self {
        let mut all = Self::default();
        for demand in demands {
            all.visible |= demand.visible;
            for repo in &demand.detail {
                if !all.details.contains(repo) {
                    all.details.push(repo.clone());
                }
            }
            if let Some(hint) = demand.hint.as_ref().filter(|hint| !hint.is_empty())
                && !all.hints.contains(hint)
            {
                all.hints.push(hint.clone());
            }
        }
        all
    }

    fn detailed(&self, repo: &str) -> bool {
        self.details.iter().any(|r| r == repo)
    }

    fn hinted(&self, repo: &str) -> bool {
        self.hints.iter().any(|r| r == repo)
    }

    /// Whether a read must also produce the detail tier.
    pub fn wants_detail(&self, repo: &str) -> bool {
        self.detailed(repo) || self.hinted(repo)
    }

    /// `None` when nothing asks for the repository. `warm_only`: the pending
    /// read only warms a hinted repository's detail.
    pub fn priority(
        &self,
        repo: &str,
        selected: Option<&str>,
        mutation: bool,
        warm_only: bool,
    ) -> Option<Priority> {
        if !self.visible && !self.wants_detail(repo) {
            return None;
        }
        Some(if mutation {
            Priority::Mutation
        } else if self.detailed(repo) {
            Priority::Detail
        } else if warm_only && self.hinted(repo) {
            Priority::Hint
        } else if self.visible && selected == Some(repo) {
            Priority::Selected
        } else if self.visible {
            Priority::Visible
        } else {
            Priority::Hint
        })
    }
}

/// A change since the last read started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Dirty {
    pub first_at: u64,
    pub last_at: u64,
    /// A manual refresh or finished mutation: no debounce.
    pub immediate: bool,
}

impl Dirty {
    pub fn mark(previous: Option<Dirty>, now: u64, immediate: bool) -> Self {
        Self {
            first_at: previous.map_or(now, |dirty| dirty.first_at),
            last_at: now,
            immediate: immediate || previous.is_some_and(|dirty| dirty.immediate),
        }
    }

    /// A trailing debounce capped by a maximum wait.
    pub fn due_at(&self) -> u64 {
        if self.immediate {
            return self.first_at;
        }
        (self.last_at + DEBOUNCE_MS).min(self.first_at + MAX_WAIT_MS)
    }
}

/// The candidates to start now (priority, then oldest due) and when the next one
/// that is not yet due becomes ready. Running reads are not candidates, so any
/// number of changes during a read become one follow-up.
pub(crate) fn plan<K>(
    candidates: Vec<(K, Priority, Dirty)>,
    now: u64,
    running: usize,
    concurrency: usize,
) -> (Vec<K>, Option<u64>) {
    let (mut due, waiting): (Vec<_>, Vec<_>) = candidates
        .into_iter()
        .partition(|(_, _, dirty)| dirty.due_at() <= now);
    due.sort_by_key(|(_, priority, dirty)| (*priority, dirty.due_at()));
    let start = due
        .into_iter()
        .take(concurrency.saturating_sub(running))
        .map(|(key, _, _)| key)
        .collect();
    let wake = waiting.iter().map(|(_, _, dirty)| dirty.due_at()).min();
    (start, wake)
}

/// Uncertain scopes are polled slowly, and only while wanted.
pub(crate) fn next_uncertain_poll(last_read_at: Option<u64>, now: u64) -> u64 {
    now.max(last_read_at.unwrap_or(now) + UNCERTAIN_POLL_MS)
}

#[cfg(test)]
#[path = "tests/policy.rs"]
mod tests;
