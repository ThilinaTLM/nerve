use std::collections::HashSet;

use serde_json::{Value, json};

use super::*;

fn issue(number: u64, updated: &str, extra: Value) -> Value {
    let mut issue = json!({
        "number": number, "title": format!("Issue {number}"), "url": "u", "state": "OPEN",
        "createdAt": "c", "updatedAt": updated, "commentCount": 0, "author": "ann",
    });
    let fields = issue.as_object_mut().unwrap();
    fields.extend(extra.as_object().unwrap().clone());
    issue
}

fn snapshot(status: &str, updated: Option<&str>, issues: Vec<Value>) -> GithubIssueSnapshot {
    serde_json::from_value(json!({
        "projectId": "proj_1", "repo": ".", "revision": 1, "status": status, "updatedAt": updated,
        "truncated": true, "disabled": false, "viewer": "Me", "issues": issues,
    }))
    .unwrap()
}

fn group(name: &str) -> CheckoutGroup {
    CheckoutGroup {
        key: format!("o/{name}"),
        name: name.into(),
        repository: name.into(),
        checked_out: HashSet::new(),
    }
}

fn source<'a>(group: &'a CheckoutGroup, snapshot: &'a GithubIssueSnapshot) -> Source<'a> {
    Source {
        group,
        snapshot: Some(snapshot),
        found: &[],
        error: None,
    }
}

fn numbers(overview: &Overview) -> Vec<Vec<u64>> {
    let of = |group: &Group| group.issues.iter().map(|issue| issue.number).collect();
    overview.groups.iter().map(of).collect()
}

#[test]
fn issues_are_grouped_filtered_and_sorted() {
    let bug = json!({ "labels": [{ "name": "Bug" }, { "name": "ui" }] });
    let mine = json!({ "author": "me", "assignees": [{ "login": "ME" }] });
    let first = snapshot(
        "fresh",
        Some("t"),
        vec![issue(1, "1", bug), issue(2, "3", mine)],
    );
    let second = snapshot("fresh", Some("t"), vec![issue(5, "2", json!({}))]);
    let (zoo, app) = (group("zoo"), group("App"));
    let sources = [source(&zoo, &first), source(&app, &second)];
    let show = |preferences: &Preferences, query| overview(&sources, preferences, query);
    let mut preferences = Preferences::default();
    let all = show(&preferences, "");
    assert_eq!(numbers(&all), [vec![5], vec![2, 1]]);
    assert_eq!((all.counts, all.labels.len()), ([3, 1, 1], 2));
    assert_eq!(numbers(&show(&preferences, "zoo issue #1")), [vec![1]]);
    assert_eq!(numbers(&show(&preferences, "BUG")), [vec![1]]);
    assert!(show(&preferences, "nothing").has_open);
    preferences.quick = Quick::Assigned;
    assert_eq!(numbers(&show(&preferences, "")), [vec![2]]);
    preferences = Preferences {
        sort: Sort::UpdatedAsc,
        ..Preferences::default()
    };
    assert_eq!(numbers(&show(&preferences, "")), [vec![5], vec![1, 2]]);
    preferences.labels = vec!["bug".into(), "UI".into()];
    assert_eq!(numbers(&show(&preferences, "")), [vec![1]]);
    assert_eq!(preferences.active_count(), 3);
}

#[test]
fn what_github_found_is_added_once() {
    let listed = snapshot("fresh", Some("t"), vec![issue(9, "9", json!({}))]);
    let found: Vec<GithubIssue> = serde_json::from_value(json!([
        issue(9, "9", json!({})),
        issue(3, "1", json!({ "title": "Other words" })),
    ]))
    .unwrap();
    let app = group("app");
    let sources = [Source {
        found: &found,
        ..source(&app, &listed)
    }];
    let shown = overview(&sources, &Preferences::default(), "issue");
    assert_eq!(numbers(&shown), [vec![9, 3]]);
}

#[test]
fn the_state_follows_the_snapshots() {
    let app = group("app");
    let state = |snapshot: &GithubIssueSnapshot| {
        overview(&[source(&app, snapshot)], &Preferences::default(), "")
    };
    // The placeholder of a list that was never read says nothing yet.
    assert_eq!(
        state(&snapshot("stale", None, vec![])).status,
        Status::Loading
    );
    let signed_out = state(&snapshot("unauthenticated", None, vec![]));
    assert_eq!(signed_out.status, Status::Unauthenticated);
    let limited = state(&snapshot("rate_limited", None, vec![]));
    assert!(limited.status == Status::Ready && limited.failed && limited.notice.is_some());
    let kept = state(&snapshot(
        "error",
        Some("t"),
        vec![issue(1, "1", json!({}))],
    ));
    assert!(!kept.failed && kept.notice.is_some());
    assert_eq!(numbers(&kept), [vec![1]]);
}
