//! The two Git reads the change monitor needs. The caller builds `nerve_files`'
//! `GitReadPort` from them, so that the monitor does not depend on Git.
use crate::git::{read_monitor_snapshot, read_repository_info};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// The repository's own git directory.
pub fn directory(repository: &Path) -> Result<PathBuf, String> {
    read_repository_info(&repository.to_string_lossy())
        .map(|info| PathBuf::from(info.git_dir))
        .map_err(|error| error.to_string())
}

/// Changes whenever something a repository view shows changed.
pub fn fingerprint(repository: &Path) -> Result<u64, String> {
    let snapshot =
        read_monitor_snapshot(&repository.to_string_lossy()).map_err(|error| error.to_string())?;
    let mut hasher = DefaultHasher::new();
    format!("{snapshot:?}").hash(&mut hasher);
    Ok(hasher.finish())
}

#[cfg(test)]
#[path = "tests/monitor_port.rs"]
mod tests;
