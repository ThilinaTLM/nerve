//! What a monitor notice says about a project or a repository.

use std::path::{Path, PathBuf};

const MAX_DIRECTORIES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeClass {
    Git,
    Directory,
}

/// Whether a notice proves nothing: a git poll means a proven fingerprint
/// change, a directory poll does not.
pub fn is_uncertain_poll(class: ScopeClass, causes: &[String]) -> bool {
    !causes.is_empty()
        && causes.iter().all(|cause| {
            cause == "poll_error" || (class == ScopeClass::Directory && cause == "poll")
        })
}

/// `<commondir>/worktrees/...` changed: a linked worktree was added, moved or
/// removed.
pub fn touches_worktree_entries(paths: &[String]) -> bool {
    paths
        .iter()
        .any(|path| path.split(['\\', '/']).any(|part| part == "worktrees"))
}

/// `None` when nothing says that remote refs changed; empty when they did but the
/// branch is unknown.
pub fn remote_ref_branches(paths: &[String]) -> Option<Vec<String>> {
    let mut found = false;
    let mut branches: Vec<String> = Vec::new();
    for path in paths {
        let path = path.replace('\\', "/");
        let parts: Vec<&str> = path.split('/').collect();
        let remotes = parts.windows(2).any(|pair| pair == ["refs", "remotes"]);
        let packed = parts.last() == Some(&"packed-refs");
        if !(remotes || packed) || path.ends_with(".lock") {
            continue;
        }
        found = true;
        let branch = format!("/{path}")
            .split_once("/refs/remotes/")
            .and_then(|(_, rest)| rest.split_once('/'))
            .filter(|(remote, branch)| !remote.is_empty() && !branch.is_empty())
            .map(|(_, branch)| branch.to_owned());
        if let Some(branch) = branch
            && branch != "HEAD"
            && !branches.contains(&branch)
        {
            branches.push(branch);
        }
    }
    found.then_some(branches)
}

/// `path` below `root` with `/` separators; `""` for the root itself.
pub(crate) fn inside(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let parts: Vec<_> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    Some(parts.join("/"))
}

pub(crate) fn changed_directories(root: &Path, paths: &[String]) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for path in paths {
        let Some(directory) = Path::new(path)
            .parent()
            .and_then(|parent| inside(root, parent))
        else {
            continue;
        };
        if !result.contains(&directory) {
            result.push(directory);
        }
    }
    result.truncate(MAX_DIRECTORIES);
    result
}

pub(crate) fn project_relative_paths(root: &Path, paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .filter_map(|path| inside(root, &PathBuf::from(path)))
        .filter(|path| !path.is_empty())
        .collect()
}

#[cfg(test)]
#[path = "tests/notice.rs"]
mod tests;
