use serde_json::json;

use super::*;

fn conversation(value: serde_json::Value) -> GithubPrConversation {
    serde_json::from_value(value).unwrap()
}

#[test]
fn timeline_interleaves_comments_and_reviews_by_time() {
    let c = conversation(json!({
        "body": "",
        "comments": [{"id": "c1", "author": "a", "body": "x", "createdAt": "2026-01-02T00:00:00Z"}],
        "reviews": [
            {"id": "r1", "author": "b", "state": "APPROVED", "body": "", "submittedAt": "2026-01-01T00:00:00Z"},
            {"id": "r2", "author": "b", "state": "COMMENTED", "body": "", "submittedAt": "2026-01-03T00:00:00Z"},
        ],
    }));
    let ids: Vec<String> = timeline(&c).iter().map(Entry::id).collect();
    assert_eq!(ids, ["review:r1", "comment:c1", "review:r2"]);
}

#[test]
fn reviewers_keep_the_latest_state_and_add_requests() {
    let c = conversation(json!({
        "body": "", "comments": [],
        "reviews": [
            {"id": "1", "author": "bob", "state": "CHANGES_REQUESTED", "body": "", "submittedAt": "2026-01-01T00:00:00Z"},
            {"id": "2", "author": "bob", "state": "COMMENTED", "body": "", "submittedAt": "2026-01-02T00:00:00Z"},
            {"id": "3", "author": "cy", "state": "APPROVED", "body": "", "submittedAt": "2026-01-02T00:00:00Z"},
            {"id": "4", "author": "me", "state": "APPROVED", "body": "", "submittedAt": "2026-01-02T00:00:00Z"},
        ],
    }));
    let overview: GithubPrOverview = serde_json::from_value(json!({
        "mergeable": null, "mergeStateStatus": null, "reviewDecision": null,
        "viewerCanMergeAsAdmin": false, "behindBy": null, "mergedAt": null, "mergedBy": null,
        "mergeCommitOid": null, "closedAt": null, "labels": [],
        "reviewRequests": [{"login": "cy"}, {"login": "dee"}],
        "mergeSettings": {"allowedMethods": []},
    }))
    .unwrap();
    let list = reviewers(Some(&c), Some(&overview), Some("me"));
    let states: Vec<(&str, ReviewerState)> =
        list.iter().map(|r| (r.login.as_str(), r.state)).collect();
    assert_eq!(
        states,
        [
            ("bob", ReviewerState::Changes),
            ("cy", ReviewerState::Approved),
            ("dee", ReviewerState::Requested),
        ]
    );
}

#[test]
fn commits_group_by_consecutive_day() {
    let commit = |oid: &str, date: &str| -> GithubPrCommit {
        serde_json::from_value(json!({
            "oid": oid, "abbrev": oid, "messageHeadline": "m", "authoredDate": date,
        }))
        .unwrap()
    };
    let now = chrono::DateTime::parse_from_rfc3339("2026-06-15T12:00:00Z")
        .unwrap()
        .timestamp_millis();
    let commits = [
        commit("a", "2026-06-15T10:00:00Z"),
        commit("b", "2026-06-15T09:00:00Z"),
        commit("c", "2026-06-14T12:00:00Z"),
    ];
    let days = commits_by_day(&commits, now);
    assert_eq!(days.len(), 2);
    assert_eq!(days[0].1.len(), 2);
    assert_eq!(days[0].0, "Today");
    assert_eq!(days[1].0, "Yesterday");
    assert_eq!(day_group(None, now), "Unknown date");
}

#[test]
fn old_ages_become_dates() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-06-15T12:00:00Z")
        .unwrap()
        .timestamp_millis();
    assert_eq!(relative_age(Some("2026-06-15T11:00:00Z"), now), "1h ago");
    assert!(relative_age(Some("2025-01-15T11:00:00Z"), now).ends_with("2025"));
    assert_eq!(relative_age(None, now), "");
}

#[test]
fn resource_keys_identify_pull_request_and_issue_urls() {
    assert_eq!(
        resource_key("https://github.com/Acme/Widget/pull/42/"),
        Some("github.com/acme/widget#42".into())
    );
    assert_eq!(
        resource_key("https://github.com/acme/widget/issues/42"),
        Some("github.com/acme/widget#42".into())
    );
    assert_eq!(resource_key("nonsense"), None);
}

#[test]
fn file_status_marks() {
    assert_eq!(file_status_letter(GithubPrFileStatus::Added), "A");
    assert_eq!(file_status_letter(GithubPrFileStatus::Changed), "M");
    assert_eq!(file_status_letter(GithubPrFileStatus::Renamed), "R");
}

#[test]
fn a_file_that_was_not_renamed_has_diff_params() {
    let core = serde_json::from_value(json!({
        "number": 7, "title": "t", "url": "u", "state": "OPEN", "isDraft": false,
        "headRefName": "feat", "baseRefName": "main", "updatedAt": "x", "author": null,
        "commentCount": 0, "additions": 0, "deletions": 0, "headSha": "abc", "createdAt": "x",
        "changedFiles": 1, "headRefOid": "head", "baseRefOid": "base",
    }))
    .unwrap();
    let file = serde_json::from_value(json!({
        "path": "a.rs", "status": "modified", "additions": 1, "deletions": 0, "changes": 1,
    }))
    .unwrap();
    let params = file_diff_params("proj_1", ".", 7, &core, &file).unwrap();
    assert_eq!(
        serde_json::to_value(params).unwrap(),
        json!({
            "projectId": "proj_1", "repo": ".", "number": 7, "path": "a.rs",
            "status": "modified", "expectedBaseRefOid": "base", "expectedHeadRefOid": "head",
        })
    );
}
