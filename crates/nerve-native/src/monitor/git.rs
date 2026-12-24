use std::fs;
use std::path::{Path, PathBuf};

/// Read-only Git operations supplied by the package composition boundary.
/// Function pointers keep the port stateless, matching the existing free functions.
#[derive(Clone, Copy)]
pub struct GitReadPort {
    pub directory: fn(&Path) -> Result<PathBuf, String>,
    pub fingerprint: fn(&Path) -> Result<u64, String>,
}

pub(crate) fn watch_paths(
    repository: &Path,
    maximum: usize,
    reads: GitReadPort,
) -> Result<Vec<PathBuf>, String> {
    let git_dir = (reads.directory)(repository)?;
    let common_dir = common_git_dir(&git_dir).unwrap_or_else(|| git_dir.clone());
    let candidates = [
        repository.to_path_buf(),
        git_dir.clone(),
        common_dir.clone(),
        common_dir.join("refs"),
        common_dir.join("refs/heads"),
        common_dir.join("refs/remotes"),
        common_dir.join("refs/tags"),
        common_dir.join("logs"),
        // Linked worktrees appear and disappear as entries here.
        common_dir.join("worktrees"),
        git_dir.join("rebase-apply"),
        git_dir.join("rebase-merge"),
        git_dir.join("sequencer"),
    ];
    let mut result = Vec::new();
    for path in candidates {
        if path.is_dir() && !result.contains(&path) {
            result.push(path);
            if result.len() == maximum {
                break;
            }
        }
    }
    Ok(result)
}

fn common_git_dir(git_dir: &Path) -> Option<PathBuf> {
    let value = fs::read_to_string(git_dir.join("commondir")).ok()?;
    let path = PathBuf::from(value.trim());
    if path.as_os_str().is_empty() {
        return None;
    }
    Some(if path.is_absolute() {
        path
    } else {
        git_dir.join(path)
    })
}

#[cfg(test)]
#[path = "tests/git.rs"]
mod tests;
