use serde_json::{Value, json};

use super::*;

fn core(state: &str, draft: bool) -> GithubPrCore {
    serde_json::from_value(json!({
        "number": 7, "title": "t", "url": "https://github.com/o/r/pull/7", "state": state,
        "isDraft": draft, "headRefName": "feat", "baseRefName": "main", "updatedAt": "x",
        "author": null, "commentCount": 0, "additions": 0, "deletions": 0, "headSha": "abc",
        "createdAt": "x", "changedFiles": 1, "headRefOid": "0123456789", "baseRefOid": "b",
    }))
    .unwrap()
}

fn overview(patch: Value) -> GithubPrOverview {
    let mut value = json!({
        "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN", "reviewDecision": null,
        "viewerCanMergeAsAdmin": false, "behindBy": null, "mergedAt": null, "mergedBy": null,
        "mergeCommitOid": null, "closedAt": null, "labels": [], "reviewRequests": [],
        "mergeSettings": {"allowedMethods": ["merge", "squash"]},
    });
    for (key, v) in patch.as_object().unwrap() {
        value[key] = v.clone();
    }
    serde_json::from_value(value).unwrap()
}

#[test]
fn ready_when_nothing_blocks() {
    let r = readiness(
        &core("OPEN", false),
        &overview(json!({})),
        GithubChecksSummaryStatus::Passing,
    );
    assert_eq!(r.status, ReadinessStatus::Ready);
    assert!(availability(&r).is_ready());
}

#[test]
fn blockers_are_listed_and_bypass_needs_admin() {
    let o = overview(
        json!({"mergeStateStatus": "BLOCKED", "reviewDecision": "REVIEW_REQUIRED", "viewerCanMergeAsAdmin": true}),
    );
    let r = readiness(&core("OPEN", false), &o, GithubChecksSummaryStatus::Failing);
    assert_eq!(r.status, ReadinessStatus::Blocked);
    assert!(
        r.reasons
            .contains(&"Required checks are failing".to_string())
    );
    assert!(r.bypassable);
    let a = availability(&r);
    assert!(matches!(
        a,
        Availability::Blocked {
            bypassable: true,
            ..
        }
    ));
    let no_admin = overview(json!({"mergeStateStatus": "BLOCKED"}));
    assert!(
        !readiness(
            &core("OPEN", false),
            &no_admin,
            GithubChecksSummaryStatus::Passing
        )
        .bypassable
    );
}

#[test]
fn conflicts_never_bypass_and_waiting_is_transient() {
    let o = overview(json!({"mergeable": "CONFLICTING", "viewerCanMergeAsAdmin": true}));
    let r = readiness(&core("OPEN", false), &o, GithubChecksSummaryStatus::Passing);
    assert!(!r.bypassable);
    let pending = readiness(
        &core("OPEN", false),
        &overview(json!({})),
        GithubChecksSummaryStatus::Pending,
    );
    assert!(matches!(
        availability(&pending),
        Availability::Waiting { .. }
    ));
    let unknown = readiness(
        &core("OPEN", false),
        &overview(json!({"mergeable": null})),
        GithubChecksSummaryStatus::Passing,
    );
    assert_eq!(unknown.status, ReadinessStatus::Unknown);
}

#[test]
fn closed_and_draft_prs_are_blocked() {
    let o = overview(json!({}));
    let closed = readiness(
        &core("MERGED", false),
        &o,
        GithubChecksSummaryStatus::Passing,
    );
    assert_eq!(closed.reasons, ["Pull request is not open"]);
    let draft = readiness(&core("OPEN", true), &o, GithubChecksSummaryStatus::Passing);
    assert_eq!(draft.reasons, ["Pull request is still a draft"]);
}

#[test]
fn methods_follow_the_repository_settings() {
    let o = overview(json!({"mergeSettings": {"allowedMethods": ["rebase", "merge"]}}));
    let methods = allowed_methods(&o);
    assert_eq!(methods, [Method::Merge, Method::Rebase]);
    assert_eq!(default_method(&methods), Some(Method::Merge));
    assert_eq!(default_method(&[]), None);
}

#[test]
fn confirmation_names_the_follow_up() {
    let c = core("OPEN", false);
    let plain = confirmation(&c, Some(Method::Squash), None, None);
    assert_eq!(plain.confirm_label, "Confirm merge");
    assert!(plain.secondary_label.is_none());
    assert!(plain.description.contains("feat into main at head 0123456"));
    let primary = confirmation(&c, Some(Method::Merge), None, Some(CheckoutKind::Primary));
    assert_eq!(primary.confirm_label, "Merge & update");
    assert_eq!(primary.secondary_label, Some("Merge only"));
    let bypass = confirmation(
        &c,
        None,
        Some("Checks are still running"),
        Some(CheckoutKind::Linked),
    );
    assert_eq!(bypass.confirm_label, "Bypass, merge & remove worktree");
    assert!(bypass.destructive);
    assert_eq!(
        FollowUp::for_checkout(Some(CheckoutKind::Linked)),
        FollowUp::RemoveWorktree
    );
    assert_eq!(FollowUp::for_checkout(None), FollowUp::Stay);
}

fn repo(path: &str, group: &str, branch: Option<&str>, primary: bool, detached: bool) -> Repo {
    serde_json::from_value(json!({
        "absDir": format!("/p/{path}"), "ahead": null, "baseBranch": "main", "behind": null,
        "changeCount": 0, "currentBranch": branch, "detached": detached, "dirty": false,
        "hasGithubRemote": true, "hasRemote": true, "hasUpstream": true, "isRepo": true,
        "mergedToBase": false, "name": path, "onBaseBranch": false, "primaryWorktree": primary,
        "relativePath": path, "stashCount": 0, "unpublishedCount": null, "worktreeGroup": group,
    }))
    .unwrap()
}

#[test]
fn checkout_looks_across_the_worktree_group() {
    let repos = [
        repo(".", "g", Some("main"), true, false),
        repo("wt", "g", Some("feat"), false, false),
        repo("elsewhere", "h", Some("feat"), true, false),
        repo("det", "g", Some("old"), false, true),
    ];
    let (kind, found) = pr_checkout(&repos, ".", "feat").unwrap();
    assert_eq!(
        (kind, found.relative_path.as_str()),
        (CheckoutKind::Linked, "wt")
    );
    assert_eq!(
        pr_checkout(&repos, ".", "main").unwrap().0,
        CheckoutKind::Primary
    );
    assert!(pr_checkout(&repos, ".", "old").is_none());
    assert!(pr_checkout(&repos, "missing", "feat").is_none());
    assert!(pr_checkout(&repos, ".", "").is_none());
}
