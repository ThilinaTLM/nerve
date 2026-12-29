//! The one review dialog's state: a queue of items, the review of the current
//! one, and the decision on exactly the content the user was shown (the web's
//! `review-queue.ts`). Reads and decisions are returned to the caller, which
//! runs them and reports back with the same request number.

use nerve_client::contracts::{
    ConfigurationDecideParams as Decide, ConfigurationReviewDetail as Detail,
    ConfigurationReviewTarget as Target,
};

use super::target::same;

pub const STALE_REVIEW_NOTICE: &str =
    "It changed while you were reviewing it. Review it again before you decide.";
pub const LOAD_FAILED: &str = "Could not load the review.";
pub const DECIDE_FAILED: &str = "Could not save your decision.";

/// Read the review of `target`.
#[derive(Debug, PartialEq)]
pub struct Load {
    pub request: u64,
    pub target: Target,
}

/// Decide on exactly the shown digest.
#[derive(Debug, PartialEq)]
pub struct Decision {
    pub request: u64,
    pub params: Decide,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Decided,
    /// The content changed: the current review, to be shown instead.
    Stale(Box<Detail>),
    Failed(String),
}

/// What a refused decision means: usually a stale digest, then `current` (a
/// fresh read) is shown.
pub fn refusal(error: String, shown: &str, current: Option<Detail>) -> Outcome {
    match current {
        Some(current) if current.digest != shown => Outcome::Stale(Box::new(current)),
        _ => Outcome::Failed(if error.is_empty() {
            DECIDE_FAILED.into()
        } else {
            error
        }),
    }
}

/// One item of the queue, as the dialog's list shows it.
#[derive(Debug)]
pub struct Entry {
    pub target: Target,
    /// Its last read review; the item is known by its id until then.
    pub review: Option<Detail>,
    /// What the user decided while the dialog is open.
    pub trusted: Option<bool>,
    /// "Not now": the queue does not come back to it by itself.
    skipped: bool,
}

#[derive(Debug, Default)]
pub struct Queue {
    pub entries: Vec<Entry>,
    pub index: usize,
    pub loading: bool,
    /// What the user sees. While the next item loads, this is still the
    /// previous one, and nothing can be decided.
    pub review: Option<Detail>,
    /// Loading or deciding failed.
    pub error: Option<String>,
    /// The item changed under the user; the new review is shown.
    pub notice: Option<String>,
    pub busy: bool,
    /// The decision being saved.
    deciding: Option<bool>,
    request: u64,
}

impl Queue {
    pub fn is_open(&self) -> bool {
        !self.entries.is_empty()
    }

    pub fn current(&self) -> Option<&Target> {
        self.entries.get(self.index).map(|e| &e.target)
    }

    pub fn has_previous(&self) -> bool {
        self.index > 0
    }

    pub fn has_next(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    /// Opens on `targets` (duplicates dropped), at `start`.
    pub fn start(&mut self, targets: Vec<Target>, start: usize) -> Option<Load> {
        let mut unique: Vec<Target> = Vec::with_capacity(targets.len());
        for target in targets {
            if !unique.iter().any(|t| same(t, &target)) {
                unique.push(target);
            }
        }
        if unique.is_empty() {
            self.close();
            return None;
        }
        let start = start.min(unique.len() - 1);
        self.entries = unique
            .into_iter()
            .map(|target| Entry {
                target,
                review: None,
                trusted: None,
                skipped: false,
            })
            .collect();
        self.review = None;
        self.show(start)
    }

    /// Records what an item is called and can do, for the list. It never
    /// changes what the user decides on.
    pub fn describe(&mut self, review: Detail) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| same(&e.target, &review.target))
        {
            entry.review = Some(review);
        }
    }

    /// Items without a decision.
    pub fn undecided(&self) -> usize {
        self.entries.iter().filter(|e| e.trusted.is_none()).count()
    }

    pub fn close(&mut self) {
        *self = Self {
            request: self.request + 1,
            ..Self::default()
        };
    }

    pub fn previous(&mut self) -> Option<Load> {
        self.has_previous()
            .then(|| self.index - 1)
            .and_then(|i| self.select(i))
    }

    pub fn next(&mut self) -> Option<Load> {
        self.has_next()
            .then(|| self.index + 1)
            .and_then(|i| self.select(i))
    }

    /// The item the queue goes to by itself: the next one that was neither
    /// decided nor skipped, going round to those before it.
    pub fn upcoming(&self) -> Option<usize> {
        let count = self.entries.len();
        (1..count)
            .map(|step| (self.index + step) % count)
            .find(|ix| self.entries[*ix].trusted.is_none() && !self.entries[*ix].skipped)
    }

    /// Not now: the item stays as it is; the upcoming one shows, or the
    /// dialog closes when there is none. Ignored while a decision is saved,
    /// and while the previous item still shows.
    pub fn skip(&mut self) -> Option<Load> {
        if self.busy || (self.loading && self.review.is_some()) {
            return None;
        }
        if let Some(entry) = self.entries.get_mut(self.index) {
            entry.skipped = true;
        }
        match self.upcoming() {
            Some(index) => self.show(index),
            None => {
                self.close();
                None
            }
        }
    }

    /// Shows the item at `index`, unless a decision is being saved.
    pub fn select(&mut self, index: usize) -> Option<Load> {
        (!self.busy && index != self.index && index < self.entries.len())
            .then(|| self.show(index))
            .flatten()
    }

    fn show(&mut self, index: usize) -> Option<Load> {
        self.index = index;
        self.error = None;
        self.notice = None;
        self.busy = false;
        self.reload()
    }

    /// Reads the current item again (Retry).
    pub fn reload(&mut self) -> Option<Load> {
        let target = self.current()?.clone();
        self.request += 1;
        self.loading = true;
        self.error = None;
        Some(Load {
            request: self.request,
            target,
        })
    }

    /// The answer to a [`Load`]; false when it came too late to matter.
    pub fn loaded(&mut self, request: u64, result: Result<Detail, String>) -> bool {
        if request != self.request {
            return false;
        }
        self.loading = false;
        match result {
            Ok(review) => {
                self.describe(review.clone());
                self.review = Some(review);
            }
            Err(e) => {
                self.review = None;
                self.error = Some(if e.is_empty() { LOAD_FAILED.into() } else { e });
            }
        }
        true
    }

    pub fn decide(&mut self, trusted: bool) -> Option<Decision> {
        let shown = self.review.as_ref()?;
        if self.busy || self.loading {
            return None;
        }
        let params = Decide {
            digest: shown.digest.clone(),
            target: shown.target.clone(),
            trusted,
        };
        self.busy = true;
        self.deciding = Some(trusted);
        self.error = None;
        self.notice = None;
        Some(Decision {
            request: self.request,
            params,
        })
    }

    pub fn decided(&mut self, request: u64, outcome: Outcome) -> Option<Load> {
        if request != self.request {
            return None;
        }
        self.busy = false;
        let trusted = self.deciding.take();
        match outcome {
            Outcome::Decided => {
                if let Some(entry) = self.entries.get_mut(self.index) {
                    entry.trusted = trusted;
                }
                self.skip()
            }
            Outcome::Stale(review) => {
                self.review = Some(*review);
                self.notice = Some(STALE_REVIEW_NOTICE.into());
                None
            }
            Outcome::Failed(error) => {
                self.error = Some(error);
                None
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/queue.rs"]
mod tests;
