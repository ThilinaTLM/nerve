//! The git services behind the workbench.

pub mod activity;
pub mod background_fetch;
mod coalescer;
mod error;
pub mod issue_sync;
pub mod metadata_cache;
pub mod operations;
mod paths;
pub mod pr_sync;
mod project_cache;
pub mod read;
mod read_errors;
pub mod read_notices;
pub mod refs;
pub mod reporting;
mod service;
mod status;
pub mod sync;
mod worktree_id;

#[cfg(test)]
#[path = "tests/fakes.rs"]
mod tests_support;

pub use error::Error;
pub use paths::relative_inside;
pub use read_errors::{is_transient_read_error, read_error, read_error_from, summary_error};
pub use service::{
    BACKGROUND_FETCH_ENV, BackgroundFetch, GitObservers, GitService, IssueList,
    OverviewObservation, PrAvailability, PrSummaries, ProbeHead, PullProbeRow,
};
pub use status::parse_porcelain_v2;
pub use worktree_id::{
    WORKTREES_DIRECTORY, is_valid_worktree_id, worktree_id_from_branch, worktree_slug,
};
