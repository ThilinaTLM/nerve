use std::collections::HashSet;

use serde_json::json;

use super::*;

fn snapshot(status: &str, viewer: Option<&str>, truncated: bool) -> GithubPrSnapshot {
    serde_json::from_value(json!({
        "projectId": "proj_1", "repo": ".", "revision": 1, "status": status, "updatedAt": null,
        "truncated": truncated, "repositoryUrl": null, "viewer": viewer, "retryAt": null, "prs": [],
    }))
    .unwrap()
}

fn group() -> CheckoutGroup {
    CheckoutGroup {
        key: "o/r".into(),
        name: "r".into(),
        repository: ".".into(),
        checked_out: HashSet::new(),
    }
}

fn input<'a>(group: &'a CheckoutGroup, snapshot: Option<&'a GithubPrSnapshot>) -> RepoInput<'a> {
    RepoInput {
        group,
        snapshot,
        found: None,
        loading: false,
        refreshing: false,
        error: None,
    }
}

#[test]
fn loading_until_a_snapshot_answers() {
    let g = group();
    let o = overview(&[input(&g, None)]);
    assert_eq!(o.status, Status::Loading);
    assert_eq!(o.repository_count, 1);
    assert!(o.sources.is_empty());
}

#[test]
fn gh_states_win_over_ready() {
    let g = group();
    let (missing, unauth, fresh) = (
        snapshot("unavailable", None, false),
        snapshot("unauthenticated", None, false),
        snapshot("fresh", Some("me"), true),
    );
    assert_eq!(
        overview(&[input(&g, Some(&missing)), input(&g, Some(&fresh))]).status,
        Status::Unavailable
    );
    assert_eq!(
        overview(&[input(&g, Some(&unauth))]).status,
        Status::Unauthenticated
    );
    let ready = overview(&[input(&g, Some(&fresh))]);
    assert_eq!(ready.status, Status::Ready);
    assert_eq!(ready.viewer.as_deref(), Some("me"));
    assert!(ready.sources[0].truncated);
    assert!(ready.notice.is_none());
}

#[test]
fn notices_explain_rate_limits_and_errors() {
    let g = group();
    let limited = snapshot("rate_limited", None, false);
    assert!(
        overview(&[input(&g, Some(&limited))])
            .notice
            .unwrap()
            .contains("rate limit")
    );
    let failed = snapshot("error", None, false);
    assert_eq!(
        overview(&[input(&g, Some(&failed))]).notice.as_deref(),
        Some("Pull request updates are temporarily unavailable.")
    );
    let mut read_failed = input(&g, None);
    read_failed.error = Some("offline");
    assert_eq!(overview(&[read_failed]).notice.as_deref(), Some("offline"));
}
