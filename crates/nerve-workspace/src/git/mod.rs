//! The git services behind the workbench.

mod error;
mod paths;
pub mod read;
mod read_errors;
mod status;
mod worktree_id;

pub use error::Error;
pub use paths::relative_inside;
pub use read_errors::{is_transient_read_error, read_error, read_error_from, summary_error};
pub use status::parse_porcelain_v2;
pub use worktree_id::{
    WORKTREES_DIRECTORY, is_valid_worktree_id, worktree_id_from_branch, worktree_slug,
};
