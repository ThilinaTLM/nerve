//! Async entry points for the agent tools and the panels: each runs the walk on a
//! blocking thread, stops it when the token is cancelled or the future is dropped,
//! and returns structured errors.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio_util::sync::CancellationToken;

use super::agent_search::{self, CANCELLED_ERROR, TIMEOUT_ERROR};
use super::content::{self, INVALID_PATTERN_CODE};
use super::entry_search::{self, EntrySearchOutput};
use super::listing;
use super::{
    ContentOptions, ContentSearchOutput, DirectoryEntry, FindOptions, FindOutput, GrepOptions,
    GrepOutput,
};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum SearchError {
    /// `column` is 1-based and points into the caller's pattern.
    #[error("{description}")]
    InvalidPattern {
        description: String,
        column: Option<u32>,
    },
    #[error("Search timed out{}.", .0.map(|ms| format!(" after {ms}ms")).unwrap_or_default())]
    Timeout(Option<u128>),
    /// The caller cancelled; nothing partial is returned.
    #[error("cancelled")]
    Cancelled,
    #[error("{0}")]
    Failed(String),
}

fn classify(message: String, timeout_ms: Option<u128>) -> SearchError {
    if message == TIMEOUT_ERROR {
        return SearchError::Timeout(timeout_ms.filter(|ms| *ms > 0));
    }
    if message == CANCELLED_ERROR {
        return SearchError::Cancelled;
    }
    let pattern = message
        .strip_prefix(INVALID_PATTERN_CODE)
        .and_then(|rest| rest.strip_prefix(':'))
        .and_then(|rest| rest.split_once(':'));
    match pattern {
        Some((column, description)) => SearchError::InvalidPattern {
            description: description.to_string(),
            column: column.parse().ok(),
        },
        None => SearchError::Failed(message),
    }
}

/// Sets the flag when dropped, so an abandoned walk stops.
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

async fn cancellable<T: Send + 'static>(
    token: &CancellationToken,
    timeout_ms: Option<u128>,
    work: impl FnOnce(Arc<AtomicBool>) -> Result<T, String> + Send + 'static,
) -> Result<T, SearchError> {
    if token.is_cancelled() {
        return Err(SearchError::Cancelled);
    }
    let flag = Arc::new(AtomicBool::new(false));
    let _stop = StopOnDrop(Arc::clone(&flag));
    let mut task = tokio::task::spawn_blocking({
        let flag = Arc::clone(&flag);
        move || work(flag)
    });
    let joined = tokio::select! {
        joined = &mut task => joined,
        () = token.cancelled() => {
            flag.store(true, Ordering::Release);
            task.await
        }
    };
    if token.is_cancelled() {
        return Err(SearchError::Cancelled);
    }
    joined
        .map_err(|error| SearchError::Failed(error.to_string()))?
        .map_err(|message| classify(message, timeout_ms))
}

/// Line search for the agent tools: files in path order, exactly `limit` matches
/// (plus context) and exact totals. Paths are relative to `display_root`.
pub async fn grep(
    display_root: PathBuf,
    roots: Vec<PathBuf>,
    options: GrepOptions,
    token: &CancellationToken,
) -> Result<GrepOutput, SearchError> {
    let timeout = options.timeout.map(|timeout| timeout.as_millis());
    cancellable(token, timeout, move |cancel| {
        agent_search::grep(&display_root, &roots, options, cancel)
    })
    .await
}

/// Glob search over regular files below `root`, in path order with an exact total.
pub async fn find_files(
    root: PathBuf,
    options: FindOptions,
    token: &CancellationToken,
) -> Result<FindOutput, SearchError> {
    let timeout = options.timeout.map(|timeout| timeout.as_millis());
    cancellable(token, timeout, move |cancel| {
        agent_search::find_files(&root, options, cancel)
    })
    .await
}

/// The interactive project search.
pub async fn search_content(
    root: PathBuf,
    options: ContentOptions,
    token: &CancellationToken,
) -> Result<ContentSearchOutput, SearchError> {
    cancellable(token, None, move |cancel| {
        content::search_content(&root, options, cancel)
    })
    .await
}

/// The interactive search for files and folders by name, binary files included.
pub async fn search_entries(
    root: PathBuf,
    options: ContentOptions,
    token: &CancellationToken,
) -> Result<EntrySearchOutput, SearchError> {
    cancellable(token, None, move |cancel| {
        entry_search::search_entries(&root, &options, &cancel)
    })
    .await
}

/// One directory of a project: directories first, then files.
pub async fn list_directory(
    root: PathBuf,
    relative: String,
    include_hidden: bool,
) -> Result<Vec<DirectoryEntry>, String> {
    tokio::task::spawn_blocking(move || listing::list_directory(&root, &relative, include_hidden))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
#[path = "tests/api.rs"]
mod tests;
