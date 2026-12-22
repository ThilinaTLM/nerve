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

#[derive(Debug, Default)]
pub struct Queue {
    pub targets: Vec<Target>,
    pub index: usize,
    pub loading: bool,
    pub review: Option<Detail>,
    /// Loading or deciding failed.
    pub error: Option<String>,
    /// The item changed under the user; the new review is shown.
    pub notice: Option<String>,
    pub busy: bool,
    request: u64,
}

impl Queue {
    pub fn is_open(&self) -> bool {
        !self.targets.is_empty()
    }

    pub fn current(&self) -> Option<&Target> {
        self.targets.get(self.index)
    }

    pub fn has_previous(&self) -> bool {
        self.index > 0
    }

    pub fn has_next(&self) -> bool {
        self.index + 1 < self.targets.len()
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
        self.targets = unique;
        self.show(start)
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
            .and_then(|i| self.show(i))
    }

    pub fn next(&mut self) -> Option<Load> {
        self.has_next()
            .then(|| self.index + 1)
            .and_then(|i| self.show(i))
    }

    /// Not now: the item stays as it is; the next one shows, or the dialog
    /// closes after the last.
    pub fn skip(&mut self) -> Option<Load> {
        if self.has_next() {
            self.show(self.index + 1)
        } else {
            self.close();
            None
        }
    }

    fn show(&mut self, index: usize) -> Option<Load> {
        self.index = index;
        self.review = None;
        self.error = None;
        self.notice = None;
        self.busy = false;
        self.reload()
    }

    /// Reads the current item again (Retry).
    pub fn reload(&mut self) -> Option<Load> {
        let target = self.current()?.clone();
        self.request += 1;
        self.loading = self.review.is_none();
        self.error = None;
        Some(Load {
            request: self.request,
            target,
        })
    }

    pub fn loaded(&mut self, request: u64, result: Result<Detail, String>) {
        if request != self.request {
            return;
        }
        self.loading = false;
        match result {
            Ok(review) => self.review = Some(review),
            Err(e) => {
                self.review = None;
                self.error = Some(if e.is_empty() { LOAD_FAILED.into() } else { e });
            }
        }
    }

    pub fn decide(&mut self, trusted: bool) -> Option<Decision> {
        let shown = self.review.as_ref()?;
        if self.busy {
            return None;
        }
        let params = Decide {
            digest: shown.digest.clone(),
            target: shown.target.clone(),
            trusted,
        };
        self.busy = true;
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
        match outcome {
            Outcome::Decided => self.skip(),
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
