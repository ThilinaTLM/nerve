//! Merging a pull request: readiness, the methods, the follow-up after a
//! merge and where a PR's branch is checked out. A port of the web's
//! `pr-pane-helpers.ts` (merge part), `PrMergeConfirmDialog.svelte` and
//! `prCheckout` (`git-repo-tree.ts`).

use std::collections::HashSet;

use nerve_client::contracts::{
    GitWorkspaceSnapshotGetResultSummariesItem as Repo, GithubChecksSummaryStatus, GithubPrCore,
    GithubPrOverview,
};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Method {
    Merge,
    Squash,
    Rebase,
}

pub const METHODS: [Method; 3] = [Method::Merge, Method::Squash, Method::Rebase];

impl Method {
    pub fn label(self) -> &'static str {
        match self {
            Method::Merge => "Create a merge commit",
            Method::Squash => "Squash and merge",
            Method::Rebase => "Rebase and merge",
        }
    }

    /// The wire name.
    pub fn name(self) -> &'static str {
        match self {
            Method::Merge => "merge",
            Method::Squash => "squash",
            Method::Rebase => "rebase",
        }
    }
}

/// A generated string enum's wire name.
pub fn wire_name<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The merge methods the repository allows, in the menu's order.
pub fn allowed_methods(overview: &GithubPrOverview) -> Vec<Method> {
    let allowed: HashSet<String> = overview
        .merge_settings
        .allowed_methods
        .iter()
        .map(wire_name)
        .collect();
    METHODS
        .into_iter()
        .filter(|m| allowed.contains(m.name()))
        .collect()
}

pub fn default_method(methods: &[Method]) -> Option<Method> {
    METHODS.into_iter().find(|m| methods.contains(m))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadinessStatus {
    Ready,
    Blocked,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Readiness {
    pub status: ReadinessStatus,
    pub reasons: Vec<String>,
    /// The viewer may merge anyway: GitHub lets them bypass every remaining
    /// blocker.
    pub bypassable: bool,
}

/// Requirements GitHub lets permitted users bypass; conflicts, drafts and
/// disabled merge methods never are.
const BYPASSABLE: [&str; 6] = [
    "Update the branch with the latest base changes",
    "Branch protection requirements are not satisfied",
    "Checks are still running",
    "Required checks are failing",
    "Changes were requested",
    "An approving review is required",
];

fn blocked(reason: &str) -> Readiness {
    Readiness {
        status: ReadinessStatus::Blocked,
        reasons: vec![reason.to_string()],
        bypassable: false,
    }
}

pub fn readiness(
    core: &GithubPrCore,
    overview: &GithubPrOverview,
    checks: GithubChecksSummaryStatus,
) -> Readiness {
    if core.state != "OPEN" {
        return blocked("Pull request is not open");
    }
    if core.is_draft {
        return blocked("Pull request is still a draft");
    }
    if core.head_ref_oid.is_empty() || overview.mergeable.as_deref().is_none_or(|m| m == "UNKNOWN")
    {
        return Readiness {
            status: ReadinessStatus::Unknown,
            reasons: vec!["GitHub is calculating mergeability".into()],
            bypassable: false,
        };
    }
    let mut reasons: Vec<&str> = Vec::new();
    let mut push = |r: &'static str| {
        if !reasons.contains(&r) {
            reasons.push(r);
        }
    };
    if overview.mergeable.as_deref() == Some("CONFLICTING") {
        push("Resolve merge conflicts");
    }
    match overview.merge_state_status.as_deref() {
        Some("BEHIND") => push("Update the branch with the latest base changes"),
        Some("BLOCKED") => push("Branch protection requirements are not satisfied"),
        Some("DIRTY") => push("Resolve merge conflicts"),
        _ => {}
    }
    match checks {
        GithubChecksSummaryStatus::Pending => push("Checks are still running"),
        GithubChecksSummaryStatus::Failing => push("Required checks are failing"),
        _ => {}
    }
    match overview.review_decision.as_deref() {
        Some("CHANGES_REQUESTED") => push("Changes were requested"),
        Some("REVIEW_REQUIRED") => push("An approving review is required"),
        _ => {}
    }
    if overview.merge_settings.allowed_methods.is_empty() {
        push("No merge method is enabled");
    }
    if reasons.is_empty() {
        return Readiness {
            status: ReadinessStatus::Ready,
            reasons: Vec::new(),
            bypassable: false,
        };
    }
    Readiness {
        status: ReadinessStatus::Blocked,
        bypassable: overview.viewer_can_merge_as_admin
            && reasons.iter().all(|r| BYPASSABLE.contains(r)),
        reasons: reasons.into_iter().map(str::to_string).collect(),
    }
}

/// How the merge control reads: `Ready` is the only enabled state; `Waiting`
/// is transient (checks running, GitHub computing), `Blocked` needs action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    Ready,
    Waiting { reason: String, bypassable: bool },
    Blocked { reason: String, bypassable: bool },
}

impl Availability {
    pub fn is_ready(&self) -> bool {
        matches!(self, Availability::Ready)
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            Availability::Ready => None,
            Availability::Waiting { reason, .. } | Availability::Blocked { reason, .. } => {
                Some(reason)
            }
        }
    }

    pub fn bypassable(&self) -> bool {
        match self {
            Availability::Ready => false,
            Availability::Waiting { bypassable, .. } | Availability::Blocked { bypassable, .. } => {
                *bypassable
            }
        }
    }
}

const WAITING: [&str; 2] = [
    "Checks are still running",
    "GitHub is calculating mergeability",
];

pub fn availability(readiness: &Readiness) -> Availability {
    if readiness.status == ReadinessStatus::Ready {
        return Availability::Ready;
    }
    let reason = readiness.reasons.join(" \u{b7} ");
    let bypassable = readiness.bypassable;
    if readiness
        .reasons
        .iter()
        .all(|r| WAITING.contains(&r.as_str()))
    {
        Availability::Waiting { reason, bypassable }
    } else {
        Availability::Blocked { reason, bypassable }
    }
}

/// What to do locally after a merge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowUp {
    Stay,
    SwitchBaseAndPull,
    RemoveWorktree,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckoutKind {
    Primary,
    Linked,
}

impl FollowUp {
    /// Primary checkout: switch it to base. Linked worktree: it is done;
    /// remove it.
    pub fn for_checkout(checkout: Option<CheckoutKind>) -> FollowUp {
        match checkout {
            Some(CheckoutKind::Primary) => FollowUp::SwitchBaseAndPull,
            Some(CheckoutKind::Linked) => FollowUp::RemoveWorktree,
            None => FollowUp::Stay,
        }
    }
}

/// The merge confirmation's wording.
pub struct Confirmation {
    pub title: String,
    pub description: String,
    pub confirm_label: &'static str,
    /// Merges without the follow-up.
    pub secondary_label: Option<&'static str>,
    pub destructive: bool,
}

pub fn confirmation(
    core: &GithubPrCore,
    method: Option<Method>,
    bypass: Option<&str>,
    checkout: Option<CheckoutKind>,
) -> Confirmation {
    let follow_up = match checkout {
        Some(CheckoutKind::Primary) => format!(
            " The primary action then switches the primary checkout to {} and pulls it.",
            core.base_ref_name
        ),
        Some(CheckoutKind::Linked) => format!(
            " The primary action then removes the worktree that has {} checked out, and deletes the local branch. A worktree with uncommitted changes is kept.",
            core.head_ref_name
        ),
        None => String::new(),
    };
    let confirm_label = match (checkout, bypass.is_some()) {
        (Some(CheckoutKind::Primary), true) => "Bypass, merge & update",
        (Some(CheckoutKind::Primary), false) => "Merge & update",
        (Some(CheckoutKind::Linked), true) => "Bypass, merge & remove worktree",
        (Some(CheckoutKind::Linked), false) => "Merge & remove worktree",
        (None, true) => "Bypass and merge",
        (None, false) => "Confirm merge",
    };
    let sha: String = core.head_ref_oid.chars().take(7).collect();
    Confirmation {
        title: if bypass.is_some() {
            format!("Bypass requirements and merge #{}?", core.number)
        } else {
            format!("Merge pull request #{}?", core.number)
        },
        description: format!(
            "{} will merge {} into {} at head {sha}.{}{follow_up}",
            method.map_or("Merge", Method::label),
            core.head_ref_name,
            core.base_ref_name,
            bypass.map_or(String::new(), |b| format!(
                " This bypasses unmet requirements: {b}."
            )),
        ),
        confirm_label,
        secondary_label: checkout.map(|_| "Merge only"),
        destructive: bypass.is_some(),
    }
}

/// Where a PR's head branch is checked out among the worktrees of the
/// repository `repo` belongs to.
pub fn pr_checkout<'a>(
    repos: &'a [Repo],
    repo: &str,
    head_ref_name: &str,
) -> Option<(CheckoutKind, &'a Repo)> {
    if head_ref_name.is_empty() {
        return None;
    }
    let anchor = repos.iter().find(|r| r.relative_path == repo)?;
    let found = repos.iter().find(|r| {
        r.worktree_group == anchor.worktree_group
            && !r.detached
            && r.current_branch.as_deref() == Some(head_ref_name)
    })?;
    let kind = if found.primary_worktree {
        CheckoutKind::Primary
    } else {
        CheckoutKind::Linked
    };
    Some((kind, found))
}

#[cfg(test)]
#[path = "tests/merge.rs"]
mod tests;
