//! What the phone's Changes page shows, without GPUI: its rows, the words for
//! a file's and a branch's state, and the commit request.

use nerve_client::contracts::{GithubChecksSummary, GithubChecksSummaryStatus};
use nerve_ui::theme::Tone;

use super::super::model::{Area, Change, GitKey, repo_relative};
use super::super::remote::{plural, primary_action};
use super::super::repos::is_unpublished;
use crate::git::GitRepo;
use crate::github::checks::unfinished;

/// A group of files under one heading. Conflicts are a group of their own,
/// because Git reports them as both staged and unstaged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Conflicts,
    Staged,
    Unstaged,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Conflicts, Group::Staged, Group::Unstaged];

    /// Where the daemon finds the group's files.
    pub fn area(self) -> Area {
        match self {
            Group::Staged => Area::Staged,
            Group::Conflicts | Group::Unstaged => Area::Unstaged,
        }
    }

    fn holds(self, change: &Change) -> bool {
        match (is_conflict(change), self) {
            (conflict, Group::Conflicts) => conflict,
            (conflict, _) => !conflict && change.in_area(self.area()),
        }
    }
}

/// One item of the page's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// Repository, branch and pull request.
    Head,
    Loading,
    /// The first read failed, with the reason.
    Failed(String),
    Clean,
    Group {
        group: Group,
        title: &'static str,
        count: usize,
    },
    File(Group, GitKey),
}

pub fn is_conflict(change: &Change) -> bool {
    matches!(
        (change.index, change.worktree),
        ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D')
    )
}

/// The page for the changes of one worktree; `loaded` when they were read,
/// `error` when the first read failed.
pub fn rows(loaded: bool, error: Option<&str>, changes: &[Change]) -> Vec<Row> {
    let mut rows = vec![Row::Head];
    if let Some(error) = error {
        rows.push(Row::Failed(error.to_string()));
    } else if !loaded {
        rows.push(Row::Loading);
    } else if changes.is_empty() {
        rows.push(Row::Clean);
    }
    for group in Group::ALL {
        let mut files: Vec<&Change> = changes.iter().filter(|c| group.holds(c)).collect();
        if files.is_empty() {
            continue;
        }
        files.sort_by_cached_key(|c| c.repo_path().to_lowercase());
        rows.push(Row::Group {
            group,
            title: match group {
                Group::Conflicts => "Conflicts",
                Group::Staged => "Staged",
                // "Not staged" says nothing while nothing is staged.
                Group::Unstaged if rows.len() > 1 => "Not staged",
                Group::Unstaged => "Changes",
            },
            count: files.len(),
        });
        rows.extend(
            files
                .into_iter()
                .map(|c| Row::File(group, c.key(group.area()))),
        );
    }
    rows
}

/// The files listed under `group`.
pub fn files_of(rows: &[Row], group: Group) -> Vec<GitKey> {
    rows.iter()
        .filter_map(|row| match row {
            Row::File(of, key) if *of == group => Some(key.clone()),
            _ => None,
        })
        .collect()
}

/// The range of `old` to replace, and the rows of `new` that go there, so
/// that the list keeps its place.
pub fn changed_range(old: &[Row], new: &[Row]) -> (std::ops::Range<usize>, usize) {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let end = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (start..old.len() - end, new.len() - end - start)
}

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

/// A file's state in a word, its tone, and where the file is.
pub fn describe(change: &Change, area: Area) -> (&'static str, Tone, String) {
    let (folder, _) = split(change.repo_path());
    let code = match area {
        Area::Staged => change.index,
        Area::Unstaged => change.worktree,
    };
    let (state, tone) = if is_conflict(change) {
        ("Conflict", Tone::Destructive)
    } else if change.untracked {
        ("New", Tone::Success)
    } else {
        match code {
            'A' => ("Added", Tone::Success),
            'D' => ("Deleted", Tone::Destructive),
            'R' => ("Renamed", Tone::Info),
            'C' => ("Copied", Tone::Info),
            _ => ("Modified", Tone::Warning),
        }
    };
    let from = change
        .renamed_from
        .as_deref()
        .filter(|_| state == "Renamed" || state == "Copied");
    let Some(from) = from else {
        return (state, tone, folder.to_string());
    };
    let from = repo_relative(&change.repo, from);
    let (old_folder, name) = split(from);
    if old_folder != folder {
        // One line has no room for both folders.
        let state = if state == "Renamed" {
            "Moved from"
        } else {
            "Copied from"
        };
        return (state, tone, from.to_string());
    }
    let place = if folder.is_empty() {
        format!("from {name}")
    } else {
        format!("{folder} \u{b7} from {name}")
    };
    (state, tone, place)
}

/// How the branch stands to its remote.
pub fn sync_line(repo: &GitRepo) -> String {
    if repo.detached || repo.current_branch.is_none() {
        return "Not on a branch".into();
    }
    if !repo.has_remote {
        return "No remote".into();
    }
    if is_unpublished(repo) {
        return match repo.unpublished_count.unwrap_or(0) {
            0 => "Not published".into(),
            n => format!("Not published \u{b7} {}", plural(n, "commit")),
        };
    }
    let behind = repo.behind.unwrap_or(0).max(0) as u64;
    let ahead = repo.ahead.unwrap_or(0).max(0) as u64;
    match (behind, ahead) {
        (0, 0) => "Up to date".into(),
        (behind, 0) => format!("{} to pull", plural(behind, "commit")),
        (0, ahead) => format!("{} to push", plural(ahead, "commit")),
        (behind, ahead) => format!("{behind} to pull \u{b7} {ahead} to push"),
    }
}

/// The label of the branch's one remote action, and whether something waits
/// for it.
pub fn sync_label(repo: &GitRepo) -> (String, bool) {
    if is_unpublished(repo) {
        return (primary_action(repo).label.into(), true);
    }
    let behind = repo.behind.unwrap_or(0).max(0);
    let ahead = repo.ahead.unwrap_or(0).max(0);
    let label = match (behind, ahead) {
        (0, 0) => primary_action(repo).label.to_string(),
        (behind, 0) => format!("Pull {behind}"),
        (0, ahead) => format!("Push {ahead}"),
        (behind, ahead) => format!("Pull {behind}, push {ahead}"),
    };
    (label, behind > 0 || ahead > 0)
}

/// A pull request's checks in a few words.
pub fn checks_line(checks: &GithubChecksSummary) -> String {
    let total = checks.total;
    if checks.status == GithubChecksSummaryStatus::None {
        "No checks".into()
    } else if checks.failed > 0 {
        format!("{} of {total} checks failed", checks.failed)
    } else if unfinished(checks) != (0, 0) {
        format!("{} of {total} checks passed", checks.passed)
    } else {
        format!("{} passed", plural(checks.passed, "check"))
    }
}

/// The commit button: committing is asked of an agent, as the composer's
/// "Commit changes" suggestion does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub label: String,
    /// `None` while the changes cannot be committed.
    pub prompt: Option<String>,
}

/// What can be committed of `changes`: what is staged, or everything.
pub fn commit(repo: &GitRepo, changes: &[Change]) -> Option<Commit> {
    if changes.is_empty() {
        return None;
    }
    let count = |of: &dyn Fn(&Change) -> bool| changes.iter().filter(|c| of(c)).count() as u64;
    let conflicts = count(&is_conflict);
    if conflicts > 0 {
        return Some(Commit {
            label: format!("Resolve {} to commit", plural(conflicts, "conflict")),
            prompt: None,
        });
    }
    let staged = count(&|c| c.staged);
    // The words of the daemon's suggestions (`prompt-suggestion-builtins.ts`),
    // which never commit to the base branch of a repository with a remote.
    let what = if staged > 0 {
        "only the staged changes"
    } else {
        "the changes"
    };
    let place = if repo.on_base_branch && repo.has_remote {
        " on a new branch"
    } else {
        ""
    };
    let scope = match repo.relative_path.as_str() {
        "." => String::new(),
        path => format!(" Do this in `{path}`."),
    };
    Some(Commit {
        label: if staged > 0 {
            format!("Commit {staged} staged")
        } else {
            format!("Commit {}", plural(changes.len() as u64, "change"))
        },
        prompt: Some(format!("Commit {what} locally{place}.{scope}")),
    })
}

#[cfg(test)]
#[path = "tests/rows.rs"]
mod tests;
