use std::sync::atomic::{AtomicBool, Ordering};

/// Cooperative cancellation only. Owners decide whether/when to await in-flight work.
#[derive(Default)]
pub(crate) struct CancellationToken(std::sync::Arc<AtomicBool>);

impl CancellationToken {
    pub(crate) fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub(crate) fn flag(&self) -> &AtomicBool {
        &self.0
    }

    /// Shares the same sticky flag with libraries that require an owned atomic.
    pub(crate) fn owned_flag(&self) -> std::sync::Arc<AtomicBool> {
        self.0.clone()
    }
}

#[cfg(test)]
#[path = "tests/cancellation.rs"]
mod tests;
