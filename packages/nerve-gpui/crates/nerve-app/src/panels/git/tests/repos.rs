use super::*;
use serde_json::json;

pub(crate) fn repo(path: &str, extra: serde_json::Value) -> GitRepo {
    let mut base = json!({
        "absDir": format!("/work/{path}"), "ahead": 0, "baseBranch": "main", "behind": 0,
        "changeCount": 0, "currentBranch": "main", "detached": false, "dirty": false,
        "hasGithubRemote": true, "hasRemote": true, "hasUpstream": true, "isRepo": true,
        "mergedToBase": false, "name": path.rsplit('/').next().unwrap(), "onBaseBranch": true,
        "primaryWorktree": true, "relativePath": path, "stashCount": 0,
        "unpublishedCount": null, "worktreeGroup": path,
    });
    base.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(base).expect("repo")
}

pub(crate) fn activity(id: &str, kind: &str, status: &str, repo: &str, at: &str) -> Activity {
    serde_json::from_value(json!({
        "id": id, "kind": kind, "title": id, "status": status, "revision": 1,
        "actions": {"cancel": true, "retry": true}, "unreadableConversations": [],
        "startedAt": at, "updatedAt": at, "scope": {"repositoryPath": repo},
    }))
    .expect("activity")
}

fn pr(state: &str, checks: &str) -> GithubPr {
    serde_json::from_value(json!({
        "additions": 0, "author": null, "baseRefName": "main",
        "checks": {"failed": 0, "passed": 1, "pending": 0, "runs": [], "status": checks, "total": 1},
        "commentCount": 0, "deletions": 0, "headRefName": "feat", "headRepository": null,
        "headSha": "abc", "isDraft": false, "labels": [], "number": 7, "reviewRequested": false,
        "state": state, "title": "t", "updatedAt": "2026-01-01T00:00:00Z", "url": "u",
    }))
    .expect("pr")
}

#[test]
fn groups_worktrees_primary_first_and_disambiguates_names() {
    let repos = [
        repo("web", json!({})),
        repo(
            "web-wt",
            json!({"worktreeGroup": "web", "primaryWorktree": false, "absDir": "/w/.worktrees/b"}),
        ),
        repo("a/api", json!({})),
        repo("b/api", json!({})),
    ];
    let groups = build_groups(&repos);
    let names: Vec<_> = groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["a/api", "b/api", "web"]);
    assert_eq!(groups[2].repos[0].relative_path, "web");
    assert_eq!(groups[2].repos.len(), 2);
}

#[test]
fn sync_state_prefers_failure_then_running_then_remote_state() {
    let mut facts = Facts::default();
    let r = repo("a", json!({"behind": 2, "ahead": 1}));
    assert_eq!(sync_state(&r, &facts).kind, SyncKind::Diverged);
    assert_eq!(
        sync_state(&repo("a", json!({"behind": 2})), &facts).kind,
        SyncKind::Behind
    );
    assert_eq!(
        sync_state(&repo("a", json!({"hasUpstream": false})), &facts).kind,
        SyncKind::Unpublished
    );
    assert_eq!(
        sync_state(&repo("a", json!({"ahead": 3})), &facts).kind,
        SyncKind::Ahead
    );
    facts.activities = vec![activity(
        "1",
        "git.push",
        "failed",
        "a",
        "2026-01-01T00:00:01Z",
    )];
    assert_eq!(sync_state(&r, &facts).kind, SyncKind::Failed);
    facts.activities = vec![activity(
        "2",
        "git.pull",
        "running",
        "a",
        "2026-01-01T00:00:01Z",
    )];
    assert_eq!(sync_state(&r, &facts).kind, SyncKind::Running);
}

#[test]
fn only_the_latest_remote_operation_can_be_a_failure() {
    let failed = activity("1", "git.push", "failed", "a", "2026-01-01T00:00:01Z");
    let later = activity("2", "git.fetch", "succeeded", "a", "2026-01-01T00:00:09Z");
    assert!(last_failure(std::slice::from_ref(&failed), "a").is_some());
    assert!(last_failure(&[failed.clone(), later], "a").is_none());
    assert!(last_failure(&[failed], "b").is_none());
}

#[test]
fn attention_rules() {
    let mut facts = Facts::default();
    let calm = repo("a", json!({"behind": 1}));
    assert!(!needs_attention(&calm, &facts));
    assert!(needs_attention(
        &repo("a", json!({"behind": 1, "ahead": 1})),
        &facts
    ));
    assert!(needs_attention(
        &repo("a", json!({"behind": 1, "dirty": true})),
        &facts
    ));
    assert!(needs_attention(
        &repo("a", json!({"mergedToBase": true, "onBaseBranch": false})),
        &facts
    ));
    facts.prs.insert("a".into(), pr("OPEN", "failing"));
    assert!(needs_attention(&calm, &facts));
    facts.prs.insert("a".into(), pr("OPEN", "passing"));
    assert!(!needs_attention(&calm, &facts));
    facts.prs.insert("a".into(), pr("MERGED", "passing"));
    assert!(needs_attention(&calm, &facts));
}

#[test]
fn filters_by_search_and_scope() {
    let repos = [
        repo("web", json!({"changeCount": 2})),
        repo("api", json!({"currentBranch": "feature/login"})),
    ];
    let groups = build_groups(&repos);
    let facts = Facts::default();
    let names = |f, s: &str| -> Vec<String> {
        filter_groups(&groups, f, s, &facts)
            .into_iter()
            .map(|s| s.group.name)
            .collect()
    };
    assert_eq!(names(Filter::All, ""), ["api", "web"]);
    assert_eq!(names(Filter::Changed, ""), ["web"]);
    assert_eq!(names(Filter::All, "login api"), ["api"]);
    assert!(names(Filter::Attention, "").is_empty());
    assert_eq!(filter_counts(&repos, &facts), [2, 1, 0]);
}

#[test]
fn collapsed_summary_picks_the_most_urgent_branch() {
    let repos = [
        repo("a", json!({"ahead": 1, "changeCount": 1})),
        repo("b", json!({"behind": 4, "changeCount": 2})),
    ];
    let summary = collapsed_summary(&repos, &Facts::default());
    assert_eq!(summary.sync.kind, SyncKind::Behind);
    assert_eq!(summary.sync_repo.unwrap().relative_path, "b");
    assert_eq!(summary.changes, 3);
}

fn rows() -> Vec<NavRow> {
    let repos = [
        repo("a", json!({})),
        repo(
            "a2",
            json!({"worktreeGroup": "a", "primaryWorktree": false}),
        ),
        repo("b", json!({})),
    ];
    let shown = filter_groups(&build_groups(&repos), Filter::All, "", &Facts::default());
    nav_rows(&shown, |key| key == "a")
}

#[test]
fn keyboard_navigation() {
    let rows = rows();
    let ids: Vec<_> = rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["g:a", "b:a", "b:a2", "g:b"]);
    let nav = |cur: &str, key: &str| navigate(&rows, Some(cur), key);
    assert_eq!(nav("g:a", "down"), Some(Nav::Focus("b:a".into())));
    assert_eq!(nav("g:b", "down"), Some(Nav::Focus("g:b".into())));
    assert_eq!(nav("g:a", "up"), Some(Nav::Focus("g:a".into())));
    assert_eq!(nav("g:a", "end"), Some(Nav::Focus("g:b".into())));
    assert_eq!(nav("g:a", "right"), Some(Nav::Focus("b:a".into())));
    assert_eq!(nav("g:b", "right"), Some(Nav::Expand("g:b".into())));
    assert_eq!(nav("g:a", "left"), Some(Nav::Collapse("g:a".into())));
    assert_eq!(nav("b:a2", "left"), Some(Nav::Focus("g:a".into())));
    assert_eq!(nav("g:b", "left"), None);
    assert_eq!(nav("b:a", "enter"), Some(Nav::Select("b:a".into())));
    assert_eq!(nav("g:a", "space"), Some(Nav::Toggle("g:a".into())));
    assert_eq!(
        navigate(&rows, None, "down"),
        Some(Nav::Focus("g:a".into()))
    );
}
