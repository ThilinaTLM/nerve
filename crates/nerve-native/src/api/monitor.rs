//! Cross-domain composition only: neither domain imports the other.
use crate::git::{read_monitor_snapshot, read_repository_info};
use crate::monitor::GitReadPort;
use crate::monitor::napi::{
    NativeMonitorHandle, NativeMonitorNotice, NativeMonitorOptions, create_monitor,
};
use napi::bindgen_prelude::Result;
use napi::threadsafe_function::ThreadsafeFunction;
use napi_derive::napi;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

#[napi]
pub fn create_change_monitor(
    options: Option<NativeMonitorOptions>,
    callback: ThreadsafeFunction<NativeMonitorNotice>,
) -> Result<NativeMonitorHandle> {
    create_monitor(
        options,
        callback,
        GitReadPort {
            directory,
            fingerprint,
        },
    )
}

fn directory(repository: &Path) -> std::result::Result<PathBuf, String> {
    read_repository_info(&repository.to_string_lossy())
        .map(|info| PathBuf::from(info.git_dir))
        .map_err(|error| error.to_string())
}

fn fingerprint(repository: &Path) -> std::result::Result<u64, String> {
    let snapshot =
        read_monitor_snapshot(&repository.to_string_lossy()).map_err(|error| error.to_string())?;
    let mut hasher = DefaultHasher::new();
    format!("{snapshot:?}").hash(&mut hasher);
    Ok(hasher.finish())
}

#[cfg(test)]
#[path = "tests/monitor.rs"]
mod tests;
