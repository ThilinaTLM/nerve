//! Replaces a file's content through a temporary file and a rename, keeping symlinks and
//! the mode.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use nerve_compat::fs_error::node_fs_error;

use super::files::failed;
use crate::ToolError;

pub fn write(path: &Path, content: &[u8]) -> Result<(), ToolError> {
    let target = nerve_compat::path::realpath(path).unwrap_or_else(|_| path.to_path_buf());
    let permissions = std::fs::metadata(&target)
        .ok()
        .map(|info| info.permissions());
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    let mut temp = target.clone().into_os_string();
    temp.push(format!(".{}.{millis}.tmp", std::process::id()));
    let temp = PathBuf::from(temp);
    let outcome = replace(&temp, &target, content, permissions);
    if outcome.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    outcome
}

fn replace(
    temp: &Path,
    target: &Path,
    content: &[u8],
    permissions: Option<std::fs::Permissions>,
) -> Result<(), ToolError> {
    std::fs::write(temp, content).map_err(|error| failed(&error, "open", Some(temp)))?;
    if let Some(permissions) = permissions {
        std::fs::set_permissions(temp, permissions)
            .map_err(|error| failed(&error, "chmod", Some(temp)))?;
    }
    rename(temp, target).map_err(|error| {
        let (from, to) = (temp.to_string_lossy(), target.to_string_lossy());
        ToolError::message(node_fs_error(&error, "rename", Some(&from), Some(&to)))
    })
}

/// Windows refuses to replace a file that a scanner or editor has open for a moment.
pub fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    for delay in [10, 25, 50, 100, 200] {
        match std::fs::rename(from, to) {
            Err(error) if cfg!(windows) && error.kind() == std::io::ErrorKind::PermissionDenied => {
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
            outcome => return outcome,
        }
    }
    std::fs::rename(from, to)
}
