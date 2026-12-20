//! Coalesces `filesystem.project.changed` notices and manual refreshes into
//! one refresh at a time, dropping notices from older generations. Ported
//! from the web's `file-panel-refresh-queue.ts` and `RefreshCoordinator`.

/// A `filesystem.project.changed` notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub generation: u64,
    pub directories: Vec<String>,
    pub full_refresh_required: bool,
}

/// What a refresh should reload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefreshScope {
    /// Everything monitored.
    Full,
    Directories(Vec<String>),
}

#[derive(Clone, Debug)]
struct Demand {
    /// `-1` for a manual refresh.
    generation: i64,
    forced: bool,
    full: bool,
    directories: Vec<String>,
}

pub struct RefreshQueue {
    observed_generation: i64,
    pending: Option<Demand>,
    in_flight: bool,
}

impl Default for RefreshQueue {
    fn default() -> Self {
        Self {
            observed_generation: -1,
            pending: None,
            in_flight: false,
        }
    }
}

impl RefreshQueue {
    fn merge(&mut self, next: Demand) {
        self.pending = Some(match self.pending.take() {
            None => next,
            Some(mut current) => {
                current.generation = current.generation.max(next.generation);
                current.forced |= next.forced;
                current.full |= next.full;
                for d in next.directories {
                    if !current.directories.contains(&d) {
                        current.directories.push(d);
                    }
                }
                current
            }
        });
    }

    /// A monitor notice.
    pub fn accept(&mut self, change: Change) {
        self.merge(Demand {
            generation: change.generation as i64,
            forced: false,
            full: change.full_refresh_required,
            directories: change.directories,
        });
    }

    /// Reloads `directories` now, whatever generation was seen (after the
    /// user changed them).
    pub fn request_directories(&mut self, directories: Vec<String>) {
        self.merge(Demand {
            generation: -1,
            forced: true,
            full: false,
            directories,
        });
    }

    /// A user refresh: reloads everything, whatever was seen before.
    pub fn request_full(&mut self) {
        self.merge(Demand {
            generation: -1,
            forced: true,
            full: true,
            directories: Vec::new(),
        });
    }

    /// The next refresh to run, unless one is in flight or the pending
    /// demand is from a generation already handled. Call
    /// [`RefreshQueue::finish`] when it ends, then `take` again.
    pub fn take(&mut self) -> Option<RefreshScope> {
        if self.in_flight {
            return None;
        }
        let demand = self.pending.take()?;
        if !demand.forced && demand.generation <= self.observed_generation {
            return None;
        }
        self.observed_generation = self.observed_generation.max(demand.generation);
        self.in_flight = true;
        Some(if demand.full {
            RefreshScope::Full
        } else {
            RefreshScope::Directories(demand.directories)
        })
    }

    pub fn finish(&mut self) {
        self.in_flight = false;
    }

    /// Whether a refresh is waiting behind the running one.
    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }
}

#[cfg(test)]
#[path = "tests/refresh.rs"]
mod tests;
