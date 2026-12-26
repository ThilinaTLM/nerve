//! Which Git diff shows a file tab's changes. The status comes from
//! `git.project.files.status.get` (project-relative paths); the diff tab
//! wants the repository's path and a path inside it.

use super::git_status::FileStatus;
use crate::git_diff::GitDiffTab;

/// The diff tab for `path` (project-relative), given the project's
/// repositories (`.` for a root one) and its file statuses; `None` for a file
/// outside every repository, unchanged or ignored. A file with working-tree
/// changes shows those (unstaged); one changed only in the index shows the
/// staged diff.
pub fn diff_tab(path: &str, repos: &[String], statuses: &[FileStatus]) -> Option<GitDiffTab> {
    // Outside the project: absolute, or a Windows drive.
    if path.starts_with('/') || path.chars().nth(1) == Some(':') {
        return None;
    }
    let status = statuses
        .iter()
        .find(|s| s.path.trim_end_matches('/') == path)?;
    if status.index == '!' || status.worktree == '!' {
        return None;
    }
    let unstaged = status.untracked || status.worktree != ' ';
    let staged = !unstaged && status.index != ' ';
    if !unstaged && !staged {
        return None;
    }
    // The deepest repository holding the file.
    let (repo, inside) = repos
        .iter()
        .filter_map(|repo| {
            let dir = repo.trim_matches('/');
            if dir.is_empty() || dir == "." {
                Some((".".to_string(), path))
            } else {
                path.strip_prefix(dir)
                    .and_then(|rest| rest.strip_prefix('/'))
                    .map(|rest| (dir.to_string(), rest))
            }
        })
        .max_by_key(|(repo, _)| if repo == "." { 0 } else { repo.len() + 1 })?;
    Some(GitDiffTab {
        repo,
        path: inside.to_string(),
        staged,
    })
}

#[cfg(test)]
#[path = "tests/changes.rs"]
mod tests;
