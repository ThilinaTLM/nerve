//! Per-read cancellation and result accounting, not a second Git engine.
use super::{ErrorKind, GitReadError};
use crate::core::cancellation::CancellationToken;
use std::cell::Cell;

pub(super) struct ReadContext<'a> {
    token: &'a CancellationToken,
    remaining: Cell<usize>,
    walked: Cell<usize>,
}
impl<'a> ReadContext<'a> {
    pub(super) fn bounded(token: &'a CancellationToken) -> Self {
        Self {
            token,
            walked: Cell::new(0),
            remaining: Cell::new(16 * 1024 * 1024),
        }
    }
    pub(super) fn check(&self) -> Result<(), GitReadError> {
        if self.token.is_cancelled() {
            return Err(GitReadError::new(
                ErrorKind::Cancelled,
                "Git metadata read cancelled",
            ));
        }
        Ok(())
    }
    pub(super) fn walk_step(&self) -> Result<(), GitReadError> {
        self.check()?;
        let count = self.walked.get() + 1;
        if count > 1_000_000 {
            return Err(GitReadError::new(
                ErrorKind::LimitExceeded,
                "Git metadata revision walk exceeds one million commits",
            ));
        }
        self.walked.set(count);
        Ok(())
    }
    pub(super) fn account(&self, bytes: usize) -> Result<(), GitReadError> {
        self.check()?;
        let remaining = self.remaining.get().checked_sub(bytes).ok_or_else(|| {
            GitReadError::new(
                ErrorKind::LimitExceeded,
                "Git metadata result exceeds 16 MiB accounting limit",
            )
        })?;
        self.remaining.set(remaining);
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/read_context.rs"]
mod tests;
