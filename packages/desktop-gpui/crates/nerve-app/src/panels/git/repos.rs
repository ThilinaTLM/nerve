//! The repository list's rules: worktrees grouped into repositories, sync
//! and attention state, filters and keyboard navigation. Ports
//! `git-repo-tree.ts` and `git-tree-navigation.ts`. No GPUI.

use std::collections::{HashMap, HashSet};

use nerve_client::contracts::{
    Activity, ActivityStatus, GitWorkspaceSnapshotGetResultErrorsItem as ReadError,
    GithubChecksSummaryStatus, GithubPr,
};

use crate::git::GitRepo;
use crate::git_ui::branch_model::worktree_folder;

/// A repository: its primary checkout first, then linked worktrees by folder.
#[derive(Clone, Debug)]
pub struct Group {
    pub key: String,
    pub name: String,
    pub repos: Vec<GitRepo>,
}

impl Group {
    pub fn primary(&self) -> &GitRepo {
        &self.repos[0]
    }
}

fn text_order(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// Groups worktrees into repositories, ordered by display name. Names that
/// several repositories share show their path instead.
pub fn build_groups(repos: &[GitRepo]) -> Vec<Group> {
    let mut order: Vec<String> = Vec::new();
    let mut members: HashMap<String, Vec<GitRepo>> = HashMap::new();
    for repo in repos.iter().filter(|r| r.is_repo) {
        if !members.contains_key(&repo.worktree_group) {
            order.push(repo.worktree_group.clone());
        }
        members
            .entry(repo.worktree_group.clone())
            .or_default()
            .push(repo.clone());
    }
    let mut groups: Vec<Group> = order
        .into_iter()
        .map(|key| {
            let mut repos = members.remove(&key).unwrap_or_default();
            repos.sort_by(|a, b| {
                b.primary_worktree
                    .cmp(&a.primary_worktree)
                    .then_with(|| text_order(&worktree_folder(a), &worktree_folder(b)))
            });
            Group {
                name: repos[0].name.clone(),
                key,
                repos,
            }
        })
        .collect();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for g in &groups {
        *seen.entry(g.name.clone()).or_default() += 1;
    }
    for g in &mut groups {
        if seen[&g.name] > 1 {
            g.name = g.primary().relative_path.clone();
        }
    }
    groups.sort_by(|a, b| text_order(&a.name, &b.name));
    groups
}

/// The selection a project starts with: the first branch of the first repository.
pub fn default_selected(repos: &[GitRepo]) -> Option<String> {
    build_groups(repos)
        .first()
        .map(|g| g.repos[0].relative_path.clone())
}

// ---------- remote operations ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RemoteOp {
    Fetch,
    Pull,
    Push,
    Sync,
    SwitchBase,
}

impl RemoteOp {
    pub const ALL: [RemoteOp; 5] = [
        RemoteOp::Fetch,
        RemoteOp::Pull,
        RemoteOp::Push,
        RemoteOp::Sync,
        RemoteOp::SwitchBase,
    ];

    pub fn activity_kind(self) -> &'static str {
        match self {
            RemoteOp::Fetch => "git.fetch",
            RemoteOp::Pull => "git.pull",
            RemoteOp::Push => "git.push",
            RemoteOp::Sync => "git.sync",
            RemoteOp::SwitchBase => "git.switchBaseAndPull",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            RemoteOp::Fetch => "Fetch",
            RemoteOp::Pull => "Pull",
            RemoteOp::Push => "Push",
            RemoteOp::Sync => "Sync",
            RemoteOp::SwitchBase => "Switch to base and pull",
        }
    }
}

pub fn operation_of(activity: &Activity) -> Option<RemoteOp> {
    RemoteOp::ALL
        .into_iter()
        .find(|op| op.activity_kind() == activity.kind)
}

fn repo_of(activity: &Activity) -> Option<&str> {
    activity.scope.as_ref()?.repository_path.as_deref()
}

/// The running (else queued) activity of `op` in `repo`: stop it first,
/// never a bulk parent or another repository's work.
pub fn active_operation<'a>(
    activities: &'a [Activity],
    repo: &str,
    op: RemoteOp,
) -> Option<&'a Activity> {
    let matches = |a: &&Activity| a.kind == op.activity_kind() && repo_of(a) == Some(repo);
    activities
        .iter()
        .filter(matches)
        .find(|a| a.status == ActivityStatus::Running)
        .or_else(|| {
            activities
                .iter()
                .filter(matches)
                .find(|a| a.status == ActivityStatus::Queued)
        })
}

/// The one remote operation running (or queued) in `repo`.
pub fn running_operation<'a>(activities: &'a [Activity], repo: &str) -> Option<&'a Activity> {
    RemoteOp::ALL
        .into_iter()
        .find_map(|op| active_operation(activities, repo, op))
}

fn is_running(activity: &Activity) -> bool {
    matches!(
        activity.status,
        ActivityStatus::Running | ActivityStatus::Queued
    )
}

/// The failed remote operation to surface: only when the most recent one
/// failed (a later success, cancel or running work clears it).
pub fn last_failure<'a>(activities: &'a [Activity], repo: &str) -> Option<&'a Activity> {
    let own: Vec<&Activity> = activities
        .iter()
        .filter(|a| repo_of(a) == Some(repo) && operation_of(a).is_some())
        .collect();
    if own.iter().any(|a| is_running(a)) {
        return None;
    }
    let time = |a: &Activity| {
        a.finished_at
            .clone()
            .unwrap_or_else(|| a.updated_at.clone())
    };
    let latest = own
        .into_iter()
        .reduce(|best, a| if time(a) >= time(best) { a } else { best })?;
    (latest.status == ActivityStatus::Failed).then_some(latest)
}

pub fn failure_message(activity: &Activity) -> String {
    activity
        .error
        .as_ref()
        .map(|e| e.message.clone())
        .or_else(|| activity.message.clone())
        .unwrap_or_else(|| "Unknown error".to_string())
}

/// What the rules need to know besides the summaries.
#[derive(Default)]
pub struct Facts {
    pub activities: Vec<Activity>,
    pub errors: Vec<ReadError>,
    /// The branch's pull request, by worktree path.
    pub prs: HashMap<String, GithubPr>,
}

impl Facts {
    pub fn failure(&self, repo: &GitRepo) -> Option<&Activity> {
        last_failure(&self.activities, &repo.relative_path)
    }

    pub fn running(&self, repo: &GitRepo) -> Option<&Activity> {
        running_operation(&self.activities, &repo.relative_path)
    }

    pub fn pr(&self, repo: &GitRepo) -> Option<&GithubPr> {
        self.prs.get(&repo.relative_path)
    }

    pub fn read_error(&self, repo: &GitRepo) -> Option<&ReadError> {
        self.errors.iter().find(|e| e.repo == repo.relative_path)
    }
}

// ---------- sync, pull request and attention ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncKind {
    Failed,
    Running,
    Behind,
    Diverged,
    Unpublished,
    Ahead,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncState {
    pub kind: SyncKind,
    pub behind: i64,
    pub ahead: i64,
    pub unpublished: u64,
}

impl SyncState {
    pub const NONE: SyncState = SyncState {
        kind: SyncKind::None,
        behind: 0,
        ahead: 0,
        unpublished: 0,
    };

    /// failed > running > behind > unpublished > ahead.
    pub fn rank(&self) -> u8 {
        match self.kind {
            SyncKind::Failed => 5,
            SyncKind::Running => 4,
            SyncKind::Behind | SyncKind::Diverged => 3,
            SyncKind::Unpublished => 2,
            SyncKind::Ahead => 1,
            SyncKind::None => 0,
        }
    }
}

pub fn is_unpublished(repo: &GitRepo) -> bool {
    repo.has_remote && !repo.detached && repo.current_branch.is_some() && !repo.has_upstream
}

pub fn sync_state(repo: &GitRepo, facts: &Facts) -> SyncState {
    let behind = repo.behind.unwrap_or(0);
    let ahead = repo.ahead.unwrap_or(0);
    let make = |kind| SyncState {
        kind,
        behind,
        ahead,
        unpublished: repo.unpublished_count.unwrap_or(0),
    };
    if facts.failure(repo).is_some() {
        make(SyncKind::Failed)
    } else if facts.running(repo).is_some() {
        make(SyncKind::Running)
    } else if behind > 0 {
        make(if ahead > 0 {
            SyncKind::Diverged
        } else {
            SyncKind::Behind
        })
    } else if is_unpublished(repo) {
        make(SyncKind::Unpublished)
    } else if ahead > 0 {
        make(SyncKind::Ahead)
    } else {
        make(SyncKind::None)
    }
}

pub fn is_open_pr(pr: &GithubPr) -> bool {
    pr.state.eq_ignore_ascii_case("OPEN")
}

pub fn is_merged_pr(pr: &GithubPr) -> bool {
    pr.state.eq_ignore_ascii_case("MERGED")
}

/// The worktree could not be read; the last remote operation failed; the
/// branch's PR has failing checks or is merged; the branch is merged into
/// its base; or it is behind its upstream and also has local work. Only
/// being behind does not count.
pub fn needs_attention(repo: &GitRepo, facts: &Facts) -> bool {
    if facts.read_error(repo).is_some() || facts.failure(repo).is_some() {
        return true;
    }
    if let Some(pr) = facts.pr(repo)
        && (is_merged_pr(pr)
            || (is_open_pr(pr) && pr.checks.status == GithubChecksSummaryStatus::Failing))
    {
        return true;
    }
    if repo.merged_to_base && !repo.on_base_branch {
        return true;
    }
    repo.behind.unwrap_or(0) > 0
        && (repo.ahead.unwrap_or(0) > 0 || repo.dirty || repo.change_count > 0)
}

/// What a collapsed repository row shows for all its branches.
#[derive(Clone, Debug)]
pub struct Collapsed {
    pub sync: SyncState,
    /// The branch whose state `sync` describes.
    pub sync_repo: Option<GitRepo>,
    /// The open PR with the worst checks.
    pub pr: Option<(GitRepo, GithubPr)>,
    pub changes: u64,
}

fn checks_rank(status: GithubChecksSummaryStatus) -> u8 {
    match status {
        GithubChecksSummaryStatus::Failing => 3,
        GithubChecksSummaryStatus::Pending => 2,
        GithubChecksSummaryStatus::Passing => 1,
        GithubChecksSummaryStatus::None => 0,
    }
}

pub fn collapsed_summary(repos: &[GitRepo], facts: &Facts) -> Collapsed {
    let mut out = Collapsed {
        sync: SyncState::NONE,
        sync_repo: None,
        pr: None,
        changes: 0,
    };
    for repo in repos {
        out.changes += repo.change_count;
        let state = sync_state(repo, facts);
        if state.rank() > out.sync.rank() {
            out.sync = state;
            out.sync_repo = Some(repo.clone());
        }
        if let Some(pr) = facts.pr(repo).filter(|p| is_open_pr(p)) {
            let worse = out
                .pr
                .as_ref()
                .is_none_or(|(_, w)| checks_rank(pr.checks.status) > checks_rank(w.checks.status));
            if worse {
                out.pr = Some((repo.clone(), pr.clone()));
            }
        }
    }
    out
}

// ---------- filtering ----------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Changed,
    Attention,
}

impl Filter {
    pub fn id(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Changed => "changed",
            Filter::Attention => "attention",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "changed" => Filter::Changed,
            "attention" => Filter::Attention,
            _ => Filter::All,
        }
    }
}

/// A group with the worktrees that pass the filter.
#[derive(Clone, Debug)]
pub struct Shown {
    pub group: Group,
    pub repos: Vec<GitRepo>,
}

fn matches_search(group: &Group, repo: &GitRepo, terms: &[String]) -> bool {
    let haystack = [
        group.name.as_str(),
        &repo.name,
        &worktree_folder(repo),
        repo.current_branch.as_deref().unwrap_or("detached"),
    ]
    .join(" ")
    .to_lowercase();
    terms.iter().all(|t| haystack.contains(t))
}

pub fn filter_groups(groups: &[Group], filter: Filter, search: &str, facts: &Facts) -> Vec<Shown> {
    let terms: Vec<String> = search
        .to_lowercase()
        .split_whitespace()
        .map(Into::into)
        .collect();
    groups
        .iter()
        .filter_map(|group| {
            let repos: Vec<GitRepo> = group
                .repos
                .iter()
                .filter(|repo| {
                    matches_search(group, repo, &terms)
                        && match filter {
                            Filter::All => true,
                            Filter::Changed => repo.change_count > 0,
                            Filter::Attention => needs_attention(repo, facts),
                        }
                })
                .cloned()
                .collect();
            (!repos.is_empty()).then(|| Shown {
                group: group.clone(),
                repos,
            })
        })
        .collect()
}

/// Counts for All, Changed and Attention.
pub fn filter_counts(repos: &[GitRepo], facts: &Facts) -> [usize; 3] {
    [
        repos.len(),
        repos.iter().filter(|r| r.change_count > 0).count(),
        repos.iter().filter(|r| needs_attention(r, facts)).count(),
    ]
}

// ---------- keyboard navigation ----------

/// A visible row of the list, in display order. Ids are `g:<group>` for
/// repositories and `b:<path>` for branches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavRow {
    pub id: String,
    pub repository: bool,
    pub parent: Option<String>,
    pub expanded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nav {
    Focus(String),
    Expand(String),
    Collapse(String),
    Toggle(String),
    Select(String),
}

pub fn group_row_id(key: &str) -> String {
    format!("g:{key}")
}

pub fn branch_row_id(path: &str) -> String {
    format!("b:{path}")
}

/// The visible rows: a repository row, then its branches when it is open.
pub fn nav_rows(shown: &[Shown], is_open: impl Fn(&str) -> bool) -> Vec<NavRow> {
    shown
        .iter()
        .flat_map(|s| {
            let open = is_open(&s.group.key);
            let id = group_row_id(&s.group.key);
            let mut rows = vec![NavRow {
                id: id.clone(),
                repository: true,
                parent: None,
                expanded: open,
            }];
            if open {
                rows.extend(s.repos.iter().map(|r| NavRow {
                    id: branch_row_id(&r.relative_path),
                    repository: false,
                    parent: Some(id.clone()),
                    expanded: false,
                }));
            }
            rows
        })
        .collect()
}

/// Up/Down move between visible rows, Right expands a repository or moves to
/// its first branch, Left collapses or moves to the parent, Enter/Space
/// selects a branch (and toggles a repository), Home/End jump.
pub fn navigate(rows: &[NavRow], current: Option<&str>, key: &str) -> Option<Nav> {
    if rows.is_empty() {
        return None;
    }
    let index = current.and_then(|c| rows.iter().position(|r| r.id == c));
    let at = |i: usize| rows[i.min(rows.len() - 1)].id.clone();
    let cur = index.map(|i| &rows[i]);
    match key {
        "down" => Some(Nav::Focus(at(index.map_or(0, |i| i + 1)))),
        "up" => Some(Nav::Focus(at(index.map_or(0, |i| i.saturating_sub(1))))),
        "home" => Some(Nav::Focus(at(0))),
        "end" => Some(Nav::Focus(at(rows.len() - 1))),
        "right" => {
            let cur = cur.filter(|c| c.repository)?;
            if !cur.expanded {
                return Some(Nav::Expand(cur.id.clone()));
            }
            let first = rows.get(index? + 1)?;
            (first.parent.as_deref() == Some(&cur.id)).then(|| Nav::Focus(first.id.clone()))
        }
        "left" => {
            let cur = cur?;
            if cur.repository {
                cur.expanded.then(|| Nav::Collapse(cur.id.clone()))
            } else {
                cur.parent.clone().map(Nav::Focus)
            }
        }
        "enter" | "space" => {
            let cur = cur?;
            Some(if cur.repository {
                Nav::Toggle(cur.id.clone())
            } else {
                Nav::Select(cur.id.clone())
            })
        }
        _ => None,
    }
}

/// Worktree paths a bulk operation covers: repositories with a remote,
/// primary checkouts only for "Back to base".
pub fn bulk_targets(repos: &[GitRepo], primary_only: bool) -> Vec<&GitRepo> {
    repos
        .iter()
        .filter(|r| r.has_remote && (!primary_only || r.primary_worktree))
        .collect()
}

/// Folder names taken by the worktrees of `group`.
pub fn taken_folders(group: &Group) -> HashSet<String> {
    group.repos.iter().map(worktree_folder).collect()
}

#[cfg(test)]
#[path = "tests/repos.rs"]
pub(crate) mod tests;
