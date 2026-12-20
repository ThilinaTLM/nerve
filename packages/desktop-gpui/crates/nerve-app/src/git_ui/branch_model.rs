//! Branch lists for the picker and the dialog: filtering, grouping,
//! sorting and the rules around them. Ports `groupBranchesForDialog`,
//! `canDeleteBranch` and `isPlausibleBranchName` (`git-panel-controller.ts`),
//! `splitBranchName` and `checkedOutElsewhere` (`git-repo-tree.ts`). No GPUI.

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::git::GitRepo;
use crate::relative_time::{RelativeStyle, relative_time_label};
use chrono::DateTime;

pub use nerve_client::contracts::GitBranchesListResultBranchesItem as GitBranch;

/// An open pull request's head, as the PR snapshot lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrHead {
    pub number: u64,
    pub head_ref_name: String,
    /// `owner/name` of the head repository (`None` for a deleted fork).
    pub head_repository: Option<String>,
    pub is_draft: bool,
}

/// The open pull requests of one repository (`repository` is `owner/name`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrHeads {
    pub repository: String,
    pub prs: Vec<PrHead>,
}

/// One branch with what the lists show next to it.
#[derive(Clone, Debug, PartialEq)]
pub struct BranchRow {
    pub branch: GitBranch,
    pub pull_request: Option<PrHead>,
    /// Long relative age ("3d ago"); empty when the tip's time is unknown.
    pub age: String,
}

impl BranchRow {
    /// "Updated 3d ago", as the dialog row shows it.
    pub fn updated_label(&self) -> String {
        if self.age.is_empty() {
            "Update time unavailable".to_string()
        } else {
            format!("Updated {}", self.age)
        }
    }

    pub fn is_base(&self, base: &str) -> bool {
        !self.branch.remote && self.branch.name == base
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BranchGroups {
    pub all: Vec<BranchRow>,
    pub local: Vec<BranchRow>,
    pub remote: Vec<BranchRow>,
}

/// `origin/feature` is `feature` for a remote branch.
pub fn branch_head_name(branch: &GitBranch) -> &str {
    if !branch.remote {
        return &branch.name;
    }
    match branch.name.split_once('/') {
        Some((_, rest)) => rest,
        None => &branch.name,
    }
}

fn timestamp(branch: &GitBranch) -> Option<i64> {
    let at = branch.updated_at.as_deref()?;
    DateTime::parse_from_rfc3339(at)
        .ok()
        .map(|t| t.timestamp_millis())
}

/// Case-insensitive, like `localeCompare`; ties fall back to the raw text.
fn by_name(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// Filters, annotates and sorts `branches`: current first, then the base
/// branch, then the most recently updated, then by name. A filter matches
/// the name, upstream or `#<PR number>`. Only open PRs whose head is in the
/// repository itself (not a fork) become badges; the first per head wins.
pub fn group_branches(
    branches: &[GitBranch],
    filter: &str,
    base_branch: Option<&str>,
    pr_heads: Option<&PrHeads>,
    now_ms: i64,
) -> BranchGroups {
    let mut eligible: HashMap<&str, &PrHead> = HashMap::new();
    if let Some(heads) = pr_heads {
        let repository = heads.repository.to_lowercase();
        for pr in &heads.prs {
            if pr.head_repository.as_deref().map(str::to_lowercase) != Some(repository.clone()) {
                continue;
            }
            eligible.entry(pr.head_ref_name.as_str()).or_insert(pr);
        }
    }
    let query = filter.trim().to_lowercase();
    let mut rows: Vec<BranchRow> = branches
        .iter()
        .map(|branch| BranchRow {
            pull_request: eligible
                .get(branch_head_name(branch))
                .map(|pr| (*pr).clone()),
            age: relative_time_label(branch.updated_at.as_deref(), RelativeStyle::Long, now_ms),
            branch: branch.clone(),
        })
        .filter(|row| {
            query.is_empty()
                || [
                    row.branch.name.clone(),
                    row.branch.upstream.clone().unwrap_or_default(),
                    row.pull_request
                        .as_ref()
                        .map(|pr| format!("#{}", pr.number))
                        .unwrap_or_default(),
                ]
                .iter()
                .any(|value| value.to_lowercase().contains(&query))
        })
        .collect();
    rows.sort_by(|left, right| {
        right
            .branch
            .current
            .cmp(&left.branch.current)
            .then_with(|| {
                let is_base = |row: &BranchRow| base_branch.is_some_and(|b| row.is_base(b));
                is_base(right).cmp(&is_base(left))
            })
            // Newest first; unknown times last.
            .then_with(|| timestamp(&right.branch).cmp(&timestamp(&left.branch)))
            .then_with(|| by_name(&left.branch.name, &right.branch.name))
    });
    BranchGroups {
        local: rows.iter().filter(|r| !r.branch.remote).cloned().collect(),
        remote: rows.iter().filter(|r| r.branch.remote).cloned().collect(),
        all: rows,
    }
}

/// Only local branches that are neither checked out nor the base can go.
pub fn can_delete_branch(branch: &GitBranch, base_branch: Option<&str>) -> bool {
    !branch.remote && !branch.current && base_branch != Some(branch.name.as_str())
}

/// A light guard so create stays disabled for obviously invalid names; git
/// performs the authoritative validation.
pub fn is_plausible_branch_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && !name.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
        && !name.starts_with('-')
        && !name.starts_with('/')
        && !name.ends_with('/')
        && !name.contains("..")
}

const KEEP_LEADING: usize = 12;
const KEEP_TRAILING: usize = 10;

/// Splits a branch name for the trigger: the head may shrink with an
/// ellipsis, the tail never does. Short names stay whole.
pub fn split_branch_name(name: &str) -> (String, String) {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= KEEP_LEADING + KEEP_TRAILING {
        return (name.to_string(), String::new());
    }
    let at = chars.len() - KEEP_TRAILING;
    (chars[..at].iter().collect(), chars[at..].iter().collect())
}

/// The last path segment of a worktree; worktrees are identified by it.
pub fn worktree_folder(repo: &GitRepo) -> String {
    repo.abs_dir
        .split(['/', '\\'])
        .rfind(|segment| !segment.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| repo.name.clone())
}

/// Branches checked out in the other worktrees of `repo`'s repository,
/// by branch name to the worktree's folder.
pub fn checked_out_elsewhere(repos: &[GitRepo], repo: &GitRepo) -> HashMap<String, String> {
    repos
        .iter()
        .filter(|other| {
            other.worktree_group == repo.worktree_group && other.relative_path != repo.relative_path
        })
        .filter_map(|other| Some((other.current_branch.clone()?, worktree_folder(other))))
        .collect()
}

/// The text of the path in the picker's labels: the project root is named.
pub fn repo_path_label(repo: &GitRepo) -> String {
    if repo.relative_path == "." {
        "project root".to_string()
    } else {
        repo.relative_path.clone()
    }
}

#[cfg(test)]
#[path = "tests/branch_model.rs"]
mod tests;
