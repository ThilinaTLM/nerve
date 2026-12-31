mod ancestry;
mod error;
mod file_diff;
mod model;
pub mod project;
mod project_status;
pub mod read;
mod read_context;
mod repository;

pub use crate::error::ErrorDetail;
pub use ancestry::{check as check_ancestry, is_merged, resolve_revision, validate_branch_name};
pub use error::{ErrorKind, GitReadError};
pub use file_diff::read as read_file_diff;
pub use model::*;
pub use repository::read_snapshot;
pub use repository::{count_unpublished, read_info as read_repository_info};

pub use repository::read_monitor_snapshot;

#[cfg(test)]
pub mod test_support;
