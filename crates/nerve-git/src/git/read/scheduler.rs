//! Process-wide queues in front of the two admitted reads and the isolated
//! reader, separate from the Git network limit.

use std::sync::LazyLock;
use std::time::Duration;

use tokio::time::{Instant, sleep, sleep_until};
use tokio_util::sync::CancellationToken;

use crate::cli::GitError;
use crate::git::{ErrorDetail, ErrorKind};
use crate::lanes::{GitCtx, GitLanes};

/// The message of a full read queue.
pub const QUEUE_FULL: &str = "Git operation queue is full";

const DEADLINE: Duration = Duration::from_secs(120);
const FIRST_RETRY: Duration = Duration::from_millis(25);
const LAST_RETRY: Duration = Duration::from_millis(250);

static READS: LazyLock<GitLanes> = LazyLock::new(|| GitLanes::with_limits(2, 64));
/// Keeps the reader's own queue from overflowing on projects with many filtered
/// repositories.
static ISOLATED: LazyLock<GitLanes> = LazyLock::new(|| GitLanes::with_limits(2, 256));

impl From<GitError> for ErrorDetail {
    fn from(error: GitError) -> Self {
        match error {
            GitError::Cancelled => Self::new(ErrorKind::Cancelled, "Git read cancelled", false),
            GitError::QueueFull | GitError::AdmissionFull => {
                Self::new(ErrorKind::LimitExceeded, QUEUE_FULL, true)
            }
            other => Self::new(ErrorKind::Internal, other.to_string(), false),
        }
    }
}

/// Runs a discovery, snapshot or metadata read in turn. Only a retryable capacity
/// rejection is retried (the change monitor shares the native cap). The deadline,
/// at most 120 s from now, covers waiting and reading.
pub async fn run_scheduled<T>(
    cancel: &CancellationToken,
    deadline: Option<Instant>,
    mut run: impl AsyncFnMut(CancellationToken) -> Result<T, ErrorDetail>,
) -> Result<T, ErrorDetail> {
    let latest = Instant::now() + DEADLINE;
    let deadline = deadline.map_or(latest, |deadline| deadline.min(latest));
    let expired = || {
        ErrorDetail::new(
            ErrorKind::LimitExceeded,
            "Native Git read deadline exceeded. Retry after other work finishes.",
            true,
        )
    };
    let combined = cancel.child_token();
    if deadline <= Instant::now() {
        return Err(expired());
    }
    let ctx = GitCtx::new(combined.clone());
    let work = READS.with_network_permit(&ctx, async |_| {
        let mut delay = FIRST_RETRY;
        loop {
            let result = run(combined.clone()).await;
            match result {
                Err(error) if error.category == ErrorKind::LimitExceeded && error.retryable => {
                    tokio::select! {
                        () = combined.cancelled() => return Err(GitError::Cancelled.into()),
                        () = sleep(delay) => {}
                    }
                    delay = (delay * 2).min(LAST_RETRY);
                }
                result => return result,
            }
        }
    });
    tokio::pin!(work);
    let result = tokio::select! {
        biased;
        result = &mut work => result,
        // The read is told to stop and awaited, never abandoned.
        () = sleep_until(deadline) => {
            combined.cancel();
            let _ = work.await;
            return Err(expired());
        }
    };
    if cancel.is_cancelled() {
        return Err(GitError::Cancelled.into());
    }
    result
}

/// Admits one isolated read into the two that reach the reader.
pub async fn run_isolated_read<T>(
    cancel: &CancellationToken,
    run: impl AsyncFnOnce() -> Result<T, ErrorDetail>,
) -> Result<T, ErrorDetail> {
    let ctx = GitCtx::new(cancel.clone());
    ISOLATED
        .with_network_permit(&ctx, async |_| {
            if cancel.is_cancelled() {
                return Err(GitError::Cancelled.into());
            }
            run().await
        })
        .await
}
