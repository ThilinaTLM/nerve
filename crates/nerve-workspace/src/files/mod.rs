//! The project files behind the workbench panels: listing, search, editing,
//! media, uploads and the folder picker.

pub mod browser;
pub mod content;
#[cfg(windows)]
mod known_folders;
mod links;
pub mod listing;
pub mod media;
pub mod mutations;
mod names;
mod paths;
pub mod search;

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::ServiceError;
use crate::ports::Projects;

pub use paths::{is_inside, media_mime_type, native_path, resolve};

/// The directory of a registered project.
pub fn project_directory(
    projects: &dyn Projects,
    project_id: &str,
) -> Result<PathBuf, ServiceError> {
    projects
        .get(project_id)
        .map(|project| PathBuf::from(project.directory))
        .ok_or_else(|| ServiceError::internal(format!("Project not found: {project_id}")))
}

/// A file system failure with the message Node gives it.
pub(crate) fn fs_failed<'a>(
    syscall: &'a str,
    path: &'a Path,
) -> impl Fn(std::io::Error) -> ServiceError + 'a {
    move |error| {
        let path = path.to_string_lossy();
        ServiceError::internal(nerve_compat::fs_error::node_fs_error(
            &error,
            syscall,
            Some(&path),
            None,
        ))
    }
}

fn shaped<T: DeserializeOwned>(value: Value) -> Result<T, ServiceError> {
    serde_json::from_value(value).map_err(|error| ServiceError::internal(error.to_string()))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ServiceError> + Send + 'static,
) -> Result<T, ServiceError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| ServiceError::internal(error.to_string()))?
}
