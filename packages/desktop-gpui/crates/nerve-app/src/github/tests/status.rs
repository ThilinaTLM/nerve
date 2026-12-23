use serde_json::{Value, json};

use super::*;

const NOW: &str = "2026-01-02T00:00:00Z";

fn now() -> i64 {
    chrono::DateTime::parse_from_rfc3339(NOW)
        .unwrap()
        .timestamp_millis()
}

fn core(state: &str) -> GithubPrCore {
    serde_json::from_value(json!({
        "number": 7, "title": "t", "url": "https://github.com/o/r/pull/7", "state": state,
        "isDraft": false, "headRefName": "feat", "baseRefName": "main", "updatedAt": "x",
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
        "mergeSettings": {"allowedMethods": ["squash"]},
    });
    for (key, v) in patch.as_object().unwrap() {
        value[key] = v.clone();
    }
    serde_json::from_value(value).unwrap()
}

fn checks(status: &str, runs: &[&str]) -> GithubChecksSummary {
    let count = |s: &str| runs.iter().filter(|r| **r == s).count();
    serde_json::from_value(json!({
        "status": status, "total": runs.len(), "passed": count("success"),
        "failed": count("failure"), "pending": count("in_progress"),
        "runs": runs.iter().map(|s| json!({"name": "ci", "status": s, "conclusion": null})).collect::<Vec<_>>(),
    }))
    .unwrap()
}

fn problems(patch: Value, checks: &GithubChecksSummary) -> Vec<String> {
    lines(
        &core("OPEN"),
        Some(&overview(patch)),
        Some(checks),
        false,
        now(),
    )
    .into_iter()
    .filter(Line::is_problem)
    .map(|l| l.title)
    .collect()
}

#[test]
fn every_blocker_has_a_line() {
    let passing = checks("passing", &["success"]);
    let cases = [
        (json!({"mergeable": "CONFLICTING"}), "Merge conflicts"),
        (json!({"mergeStateStatus": "DIRTY"}), "Merge conflicts"),
        (json!({"mergeStateStatus": "BEHIND"}), "Behind main"),
        (json!({"mergeStateStatus": "BLOCKED"}), "Branch protection"),
        (
            json!({"reviewDecision": "REVIEW_REQUIRED"}),
            "Review required",
        ),
        (
            json!({"reviewDecision": "CHANGES_REQUESTED"}),
            "Changes requested",
        ),
        (
            json!({"mergeSettings": {"allowedMethods": []}}),
            "No merge method is enabled",
        ),
    ];
    for (patch, title) in cases {
        assert_eq!(problems(patch, &passing), [title]);
    }
    let failing = checks("failing", &["failure", "in_progress"]);
    assert_eq!(problems(json!({}), &failing), ["1 check failing"]);
    let running = checks("pending", &["in_progress"]);
    assert_eq!(problems(json!({}), &running), ["1 check running"]);
    assert!(problems(json!({"behindBy": 3}), &passing).is_empty());
}

#[test]
fn branch_protection_is_named_only_without_another_reason() {
    let passing = checks("passing", &["success"]);
    assert_eq!(
        problems(
            json!({"mergeStateStatus": "BLOCKED", "reviewDecision": "REVIEW_REQUIRED"}),
            &passing
        ),
        ["Review required"]
    );
}

#[test]
fn merged_and_closed_say_what_happened() {
    let o = overview(json!({
        "mergedBy": "ann", "mergedAt": "2026-01-01T23:55:00Z", "mergeCommitOid": "0123456789",
        "mergeable": "UNKNOWN",
    }));
    let merged = lines(&core("MERGED"), Some(&o), None, false, now());
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].title, "Merged by ann");
    assert_eq!(
        merged[0].detail.as_deref(),
        Some("5m ago \u{b7} as 0123456")
    );
    let closed = lines(&core("CLOSED"), None, None, false, now());
    assert_eq!(closed[0].title, "Closed without merging");
    assert_eq!(closed[0].detail, None);
}

#[test]
fn an_unloaded_overview_is_not_called_ready() {
    let passing = checks("passing", &["success"]);
    assert_eq!(verdict(&core("OPEN"), None, Some(&passing)), None);
    let titles = |failed| {
        lines(&core("OPEN"), None, None, failed, now())
            .into_iter()
            .map(|l| l.title)
            .collect::<Vec<_>>()
    };
    assert_eq!(titles(false), ["Checking merge status"]);
    assert_eq!(titles(true), ["Merge status unavailable"]);
}
