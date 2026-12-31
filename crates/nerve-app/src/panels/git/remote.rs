//! Remote actions, status glyphs and menus of the Git panel's rows, and the
//! worktree id rules. Ports `git-remote-actions.ts`, `git-status-glyphs.ts`,
//! the menu rules of `GitPanel.svelte` and `worktree-id.ts`. No GPUI.

use std::collections::{HashMap, HashSet};

use nerve_client::contracts::{GithubChecksSummaryStatus, GithubPr};
use nerve_ui::{IconName, Tone};

use super::repos::{
    Facts, Group, RemoteOp, SyncKind, SyncState, failure_message, is_merged_pr, operation_of,
    running_operation,
};
use crate::git::GitRepo;
use crate::git_ui::branch_model::checked_out_elsewhere;

pub fn plural(count: u64, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

// ---------- the primary remote action ----------

/// The single remote button a repository shows, chosen from its state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrimaryAction {
    pub op: RemoteOp,
    pub label: &'static str,
    pub help: String,
}

pub fn primary_action(repo: &GitRepo) -> PrimaryAction {
    let commits = |n: u64| plural(n, "commit");
    if !repo.detached && repo.current_branch.is_some() && !repo.has_upstream {
        let count = repo.unpublished_count.unwrap_or(0);
        return PrimaryAction {
            op: RemoteOp::Push,
            label: "Publish branch",
            help: format!(
                "Publish {} to origin{}",
                repo.current_branch.as_deref().unwrap_or_default(),
                if count > 0 {
                    format!(" ({})", commits(count))
                } else {
                    String::new()
                }
            ),
        };
    }
    let behind = repo.behind.unwrap_or(0).max(0) as u64;
    let ahead = repo.ahead.unwrap_or(0).max(0) as u64;
    match (behind > 0, ahead > 0) {
        (true, false) => PrimaryAction {
            op: RemoteOp::Pull,
            label: "Pull",
            help: format!("Pull {}", commits(behind)),
        },
        (false, true) => PrimaryAction {
            op: RemoteOp::Push,
            label: "Push",
            help: format!("Push {}", commits(ahead)),
        },
        (true, true) => PrimaryAction {
            op: RemoteOp::Sync,
            label: "Sync",
            help: format!("Sync: pull {}, push {}", commits(behind), commits(ahead)),
        },
        (false, false) => PrimaryAction {
            op: RemoteOp::Sync,
            label: "Sync",
            help: "Up to date \u{b7} Sync fetches remote changes".to_string(),
        },
    }
}

/// The icon of a remote operation.
pub fn op_icon(op: RemoteOp) -> IconName {
    match op {
        RemoteOp::Fetch => IconName::CloudDownload,
        RemoteOp::Pull => IconName::ArrowDown,
        RemoteOp::Push => IconName::ArrowUp,
        RemoteOp::Sync => IconName::ArrowDownUp,
        RemoteOp::SwitchBase => IconName::ArrowRightLeft,
    }
}

pub fn action_label(repo: &GitRepo, op: RemoteOp) -> String {
    match op {
        RemoteOp::SwitchBase => format!("Back to {}", repo.base_branch),
        RemoteOp::Pull => match repo.behind.unwrap_or(0) {
            n if n > 0 => format!("Pull ({n})"),
            _ => "Pull".to_string(),
        },
        RemoteOp::Push => {
            let count = if repo.has_upstream {
                repo.ahead.unwrap_or(0).max(0) as u64
            } else {
                repo.unpublished_count.unwrap_or(0)
            };
            let base = if repo.has_upstream {
                "Push"
            } else {
                "Publish branch"
            };
            if count > 0 {
                format!("{base} ({count})")
            } else {
                base.to_string()
            }
        }
        RemoteOp::Fetch => "Fetch".to_string(),
        RemoteOp::Sync => "Sync".to_string(),
    }
}

/// Whether and why an operation can run in a worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpState {
    /// The running activity of this operation, if any.
    pub activity: Option<String>,
    pub can_stop: bool,
    /// Stopping was requested; waiting for the process.
    pub pending: bool,
    pub reason: String,
    pub disabled: bool,
    pub label: String,
}

pub fn op_state(
    repo: &GitRepo,
    op: RemoteOp,
    group: Option<&Group>,
    facts: &Facts,
    cancelling: &HashSet<String>,
) -> OpState {
    let activity = super::repos::active_operation(&facts.activities, &repo.relative_path, op);
    let pending = activity.is_some_and(|a| cancelling.contains(&a.id));
    let can_stop = activity.is_some_and(|a| a.actions.cancel) && !pending;
    let behind = repo.behind.unwrap_or(0);
    let ahead = repo.ahead.unwrap_or(0);
    let reason = if running_operation(&facts.activities, &repo.relative_path).is_some() {
        "Another operation is running in this repository.".to_string()
    } else if !repo.has_remote {
        "Add a remote first.".to_string()
    } else if op != RemoteOp::Fetch && repo.detached {
        "Check out a branch first.".to_string()
    } else if op == RemoteOp::Pull && !repo.has_upstream {
        "Configure an upstream first.".to_string()
    } else if op == RemoteOp::Pull && behind <= 0 {
        "No incoming commits.".to_string()
    } else if op == RemoteOp::Push && repo.has_upstream && ahead <= 0 {
        // Without an upstream, Push publishes the branch, even with nothing new.
        "No outgoing commits.".to_string()
    } else if op == RemoteOp::SwitchBase && repo.on_base_branch {
        format!("Already on {}.", repo.base_branch)
    } else if let Some(folder) = (op == RemoteOp::SwitchBase)
        .then(|| group.map(|g| checked_out_elsewhere(&g.repos, repo)))
        .flatten()
        .and_then(|m| m.get(&repo.base_branch).cloned())
    {
        format!(
            "{} is checked out in {folder}; Git allows a branch in one worktree only.",
            repo.base_branch
        )
    } else {
        String::new()
    };
    // A running operation of this kind is stopped, not blocked.
    let reason = if activity.is_some() {
        String::new()
    } else {
        reason
    };
    let label = action_label(repo, op);
    OpState {
        disabled: if activity.is_some() {
            !can_stop
        } else {
            !reason.is_empty()
        },
        label: if can_stop {
            format!("Stop {}", label.to_lowercase())
        } else {
            label
        },
        activity: activity.map(|a| a.id.clone()),
        can_stop,
        pending,
        reason,
    }
}

/// What a click on a sync glyph runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncClick {
    Stop(String),
    Retry(String),
    Run(RemoteOp),
    Nothing,
}

pub fn sync_click(repo: &GitRepo, state: &SyncState, facts: &Facts) -> SyncClick {
    match state.kind {
        SyncKind::Running => match facts.running(repo) {
            Some(a) => SyncClick::Stop(a.id.clone()),
            None => SyncClick::Nothing,
        },
        SyncKind::Failed => match facts.failure(repo) {
            Some(a) => SyncClick::Retry(a.id.clone()),
            None => SyncClick::Nothing,
        },
        SyncKind::Behind => SyncClick::Run(RemoteOp::Pull),
        SyncKind::Diverged | SyncKind::None => SyncClick::Run(RemoteOp::Sync),
        SyncKind::Ahead | SyncKind::Unpublished => SyncClick::Run(RemoteOp::Push),
    }
}

// ---------- glyphs ----------

/// One glyph of a row's status cluster.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub icon: Option<IconName>,
    pub spinner: bool,
    pub tone: Tone,
    /// Also the tooltip.
    pub label: String,
}

fn glyph(icon: IconName, tone: Tone, label: String) -> Glyph {
    Glyph {
        icon: Some(icon),
        spinner: false,
        tone,
        label,
    }
}

pub fn sync_glyph(
    state: &SyncState,
    operation: Option<&str>,
    failure: Option<&str>,
) -> Option<Glyph> {
    let op = operation.unwrap_or("Operation");
    let behind = plural(state.behind.max(0) as u64, "commit");
    let ahead = plural(state.ahead.max(0) as u64, "commit");
    Some(match state.kind {
        SyncKind::Running => Glyph {
            icon: None,
            spinner: true,
            tone: Tone::Neutral,
            label: format!("{op} running. Click to stop."),
        },
        SyncKind::Failed => glyph(
            IconName::CircleAlert,
            Tone::Destructive,
            format!(
                "{op} failed{}. Click to retry.",
                failure.map(|f| format!(": {f}")).unwrap_or_default()
            ),
        ),
        SyncKind::Diverged => glyph(
            IconName::ArrowDownUp,
            Tone::Warning,
            format!("{behind} to pull, {ahead} to push. Click to sync."),
        ),
        SyncKind::Behind => glyph(
            IconName::ArrowDown,
            Tone::Warning,
            format!("{behind} to pull. Click to pull."),
        ),
        SyncKind::Unpublished => glyph(
            IconName::CloudUpload,
            Tone::Neutral,
            format!(
                "Not published{}. Click to publish.",
                if state.unpublished > 0 {
                    format!(": {}", plural(state.unpublished, "commit"))
                } else {
                    String::new()
                }
            ),
        ),
        SyncKind::Ahead => glyph(
            IconName::ArrowUp,
            Tone::Neutral,
            format!("{ahead} to push. Click to push."),
        ),
        SyncKind::None => return None,
    })
}

/// Nothing urgent to show: a quiet action keeps the sync slot useful.
pub fn idle_glyph(sync: bool) -> Glyph {
    if sync {
        glyph(
            IconName::ArrowDownUp,
            Tone::Neutral,
            "Up to date. Click to sync.".into(),
        )
    } else {
        glyph(
            IconName::CloudDownload,
            Tone::Neutral,
            "Up to date. Click to fetch.".into(),
        )
    }
}

/// A worktree can sync when it tracks an upstream branch.
pub fn can_sync(repo: &GitRepo) -> bool {
    repo.has_remote && repo.has_upstream && !repo.detached
}

pub fn pr_glyph(pr: &GithubPr) -> Glyph {
    if is_merged_pr(pr) {
        return glyph(
            IconName::GitMerge,
            Tone::Info,
            format!("#{} merged", pr.number),
        );
    }
    let checks = &pr.checks;
    let (tone, text) = match checks.status {
        GithubChecksSummaryStatus::None => (Tone::Neutral, "no checks".to_string()),
        status => (
            match status {
                GithubChecksSummaryStatus::Failing => Tone::Destructive,
                GithubChecksSummaryStatus::Pending => Tone::Warning,
                _ => Tone::Success,
            },
            format!(
                "checks {}, {}/{}",
                match status {
                    GithubChecksSummaryStatus::Failing => "failing",
                    GithubChecksSummaryStatus::Pending => "pending",
                    _ => "passing",
                },
                checks.passed,
                checks.total
            ),
        ),
    };
    glyph(
        if pr.is_draft {
            IconName::GitPullRequestDraft
        } else {
            IconName::GitPullRequest
        },
        tone,
        format!(
            "#{}{}: {text}",
            pr.number,
            if pr.is_draft { " draft" } else { "" }
        ),
    )
}

/// A branch whose work is in the base branch, and what is left to do with it:
/// a linked worktree can go, the primary checkout goes back to the base.
/// `blocked` is why the latter cannot run. A linked worktree with uncommitted
/// changes still holds work, so it has no action.
pub fn merged_glyph(repo: &GitRepo, blocked: &str) -> Option<(Glyph, Option<Act>)> {
    if !repo.merged_to_base || repo.on_base_branch || !repo.has_remote {
        return None;
    }
    let base = &repo.base_branch;
    let (act, mut label) = if repo.primary_worktree {
        (
            Some(Act::Op(RemoteOp::SwitchBase)),
            format!("Merged into {base}. Click to switch to {base} and pull."),
        )
    } else if repo.change_count > 0 {
        let changes = plural(repo.change_count, "uncommitted change");
        (None, format!("Merged into {base}. {changes} left here."))
    } else {
        (
            Some(Act::RemoveWorktree),
            format!("Merged into {base}. Click to remove this worktree."),
        )
    };
    if repo.primary_worktree && !blocked.is_empty() {
        label = format!("Merged into {base}. {blocked}");
    }
    Some((glyph(IconName::GitMerge, Tone::Info, label), act))
}

/// The failed operation's name and message, for the glyph.
pub fn failure_detail(repo: &GitRepo, facts: &Facts) -> (Option<String>, Option<String>) {
    match facts.failure(repo) {
        Some(a) => (
            Some(operation_of(a).unwrap_or(RemoteOp::Sync).name().to_string()),
            Some(failure_message(a)),
        ),
        None => (None, None),
    }
}

// ---------- menus ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Op(RemoteOp),
    SwitchBranch,
    Stashes,
    NewWorktree,
    RemoveWorktree,
    OpenGithub,
    CreatePr,
    CopyUrl,
    ToggleGroup,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Item {
        act: Act,
        label: String,
        icon: IconName,
        disabled: bool,
        destructive: bool,
    },
    Separator,
}

fn item(act: Act, label: impl Into<String>, icon: IconName, disabled: bool) -> Entry {
    Entry::Item {
        act,
        label: label.into(),
        icon,
        disabled,
        destructive: false,
    }
}

/// The browser URL to start a pull request from the branch.
pub fn compare_url(url: Option<&str>, repo: &GitRepo) -> Option<String> {
    let url = url?;
    let branch = repo.current_branch.as_deref()?;
    let path: Vec<String> = branch.split('/').map(encode_component).collect();
    Some(format!(
        "{url}/compare/{}...{}?expand=1",
        encode_component(&repo.base_branch),
        path.join("/")
    ))
}

/// `encodeURIComponent`.
pub fn encode_component(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn stashes_disabled(repo: &GitRepo, facts: &Facts) -> bool {
    running_operation(&facts.activities, &repo.relative_path).is_some()
}

/// A worktree's menu: the row's context menu and the phone's `…`.
pub fn branch_menu(
    repo: &GitRepo,
    group: &Group,
    facts: &Facts,
    cancelling: &HashSet<String>,
    url: Option<&str>,
) -> Vec<Entry> {
    let op = |op: RemoteOp| {
        let s = op_state(repo, op, Some(group), facts, cancelling);
        item(
            Act::Op(op),
            s.label,
            if s.can_stop {
                IconName::Square
            } else {
                op_icon(op)
            },
            s.disabled,
        )
    };
    let mut out = vec![
        op(RemoteOp::Sync),
        op(RemoteOp::Fetch),
        op(RemoteOp::Pull),
        op(RemoteOp::Push),
        Entry::Separator,
    ];
    // Linked worktrees hold one branch; only the primary goes back to base.
    if repo.primary_worktree {
        out.push(op(RemoteOp::SwitchBase));
    }
    out.push(item(
        Act::SwitchBranch,
        "Switch branch",
        IconName::GitBranch,
        false,
    ));
    out.push(item(
        Act::Stashes,
        "Stashes",
        IconName::ArchiveRestore,
        stashes_disabled(repo, facts),
    ));
    out.push(Entry::Separator);
    out.push(item(
        Act::NewWorktree,
        "New worktree",
        IconName::GitBranchPlus,
        false,
    ));
    // The primary worktree is the repository itself: never removable.
    if !repo.primary_worktree {
        out.push(Entry::Item {
            act: Act::RemoveWorktree,
            label: "Remove worktree".into(),
            icon: IconName::Trash2,
            disabled: false,
            destructive: true,
        });
    }
    if repo.has_github_remote {
        out.push(Entry::Separator);
        out.extend(github_items(repo, facts, url, true));
    }
    out
}

fn github_items(repo: &GitRepo, facts: &Facts, url: Option<&str>, create_pr: bool) -> Vec<Entry> {
    let mut out = vec![item(
        Act::OpenGithub,
        "Open on GitHub",
        IconName::ExternalLink,
        url.is_none(),
    )];
    if create_pr {
        out.push(item(
            Act::CreatePr,
            "Create pull request",
            IconName::GitPullRequestCreateArrow,
            compare_url(url, repo).is_none() || repo.on_base_branch || facts.pr(repo).is_some(),
        ));
    }
    out.push(item(
        Act::CopyUrl,
        "Copy repository URL",
        IconName::Link,
        url.is_none(),
    ));
    out
}

/// A repository row's context menu.
pub fn repository_menu(
    group: &Group,
    open: bool,
    facts: &Facts,
    cancelling: &HashSet<String>,
    url: Option<&str>,
) -> Vec<Entry> {
    let primary = group.primary();
    let fetch = op_state(primary, RemoteOp::Fetch, Some(group), facts, cancelling);
    let mut out = vec![
        item(
            Act::NewWorktree,
            "New worktree",
            IconName::GitBranchPlus,
            false,
        ),
        Entry::Separator,
        item(
            Act::Op(RemoteOp::Fetch),
            "Fetch",
            IconName::CloudDownload,
            fetch.disabled,
        ),
    ];
    if primary.has_github_remote {
        out.extend(github_items(primary, facts, url, false));
    }
    out.push(Entry::Separator);
    out.push(item(
        Act::ToggleGroup,
        if open { "Collapse" } else { "Expand" },
        if open {
            IconName::ChevronRight
        } else {
            IconName::ChevronDown
        },
        false,
    ));
    out
}

// ---------- worktree ids ----------

pub const WORKTREES_DIRECTORY: &str = ".worktrees";
const MAX_WORKTREE_ID_LENGTH: usize = 100;

fn trim_edges(text: &str) -> &str {
    text.trim_matches(|c| c == '-' || c == '.')
}

/// Lowercase; runs outside `[a-z0-9._-]` become `-`; no leading/trailing `-` or `.`.
pub fn worktree_slug(text: &str) -> String {
    let mut out = String::new();
    let mut in_run = false;
    for c in text.trim().to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-') {
            out.push(c);
            in_run = false;
        } else if !in_run {
            out.push('-');
            in_run = true;
        }
    }
    let slug: String = trim_edges(&out)
        .chars()
        .take(MAX_WORKTREE_ID_LENGTH)
        .collect();
    trim_edges(&slug).to_string()
}

/// The default id for a branch; projects with several repositories prefix
/// the repository name.
pub fn worktree_id_from_branch(branch: &str, repo_name: &str, multi_repo: bool) -> String {
    let base = worktree_slug(branch);
    if base.is_empty() {
        return base;
    }
    let prefix = if multi_repo {
        worktree_slug(repo_name)
    } else {
        String::new()
    };
    if prefix.is_empty() {
        base
    } else {
        worktree_slug(&format!("{prefix}-{base}"))
    }
}

pub fn is_valid_worktree_id(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= MAX_WORKTREE_ID_LENGTH
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
        && !id.ends_with('.')
}

/// First free id: `id`, then `id-2`, `id-3`, … against taken folder names.
pub fn unique_worktree_id(id: &str, taken: &HashSet<String>) -> String {
    let mut candidate = id.to_string();
    let mut n = 2;
    while taken.contains(&candidate) {
        candidate = format!("{id}-{n}");
        n += 1;
    }
    candidate
}

/// What the worktree dialog is waiting on: why `branch`/`id` cannot be used.
pub fn worktree_problem(
    branch: &str,
    typed_id: &str,
    effective_id: &str,
    taken: &HashSet<String>,
    checked_out_in: Option<&str>,
) -> Option<String> {
    if branch.is_empty() {
        return None;
    }
    if let Some(folder) = checked_out_in {
        return Some(format!("{branch} is already checked out in {folder}."));
    }
    if !typed_id.is_empty() && !is_valid_worktree_id(typed_id) {
        return Some(
            "Worktree ID may use lowercase letters, digits, dots, dashes and underscores.".into(),
        );
    }
    if !typed_id.is_empty() && taken.contains(typed_id) {
        return Some(format!(
            "A worktree folder named {typed_id} already exists."
        ));
    }
    if !is_valid_worktree_id(effective_id) {
        return Some("Enter a worktree ID: the branch name has no usable characters.".into());
    }
    None
}

/// Where a new worktree lands, from the primary checkout.
pub fn worktree_preview(primary: &GitRepo, id: &str) -> String {
    let dir = if primary.relative_path == "." {
        primary.abs_dir.clone()
    } else {
        let cut = primary
            .abs_dir
            .len()
            .saturating_sub(primary.relative_path.len() + 1);
        primary.abs_dir[..cut].to_string()
    };
    format!(
        "{dir}/{WORKTREES_DIRECTORY}/{}",
        if id.is_empty() { "…" } else { id }
    )
}

/// Branches checked out elsewhere in the group, by branch to folder.
pub fn group_checked_out(group: &Group) -> HashMap<String, String> {
    group
        .repos
        .iter()
        .filter_map(|r| {
            Some((
                r.current_branch.clone()?,
                crate::git_ui::branch_model::worktree_folder(r),
            ))
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/remote.rs"]
mod tests;
