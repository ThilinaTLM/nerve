use serde_json::{Value, json};

use super::*;
use crate::github::queries::pr_search;

fn raw(patch: Value) -> PullRequest {
    let mut value = json!({
        "number": 7, "title": "Add thing", "url": "https://github.com/o/r/pull/7",
        "state": "OPEN", "isDraft": false, "headRefName": "feature", "baseRefName": "main",
        "updatedAt": "2026-01-02T00:00:00Z", "createdAt": "2026-01-01T00:00:00Z",
    });
    for (key, field) in patch.as_object().unwrap() {
        value[key] = field.clone();
    }
    serde_json::from_value(value).unwrap()
}

fn wire(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

#[test]
fn list_rows_mark_the_viewers_review_requests_and_default_what_is_missing() {
    let patch = json!({
        "author": { "login": "ann" },
        "labels": { "nodes": [{ "name": "bug" }, null] },
        "reviewRequests": { "nodes": [{ "requestedReviewer": { "login": "me" } }, null] },
    });
    let item = wire(pr_list_item(raw(patch), Some("me")));
    assert_eq!(item["author"], "ann");
    assert_eq!(item["labels"], json!(["bug"]));
    assert_eq!(item["reviewRequested"], true);
    assert_eq!(item["commentCount"], 0);
    assert_eq!(item["headSha"], "");
    let plain = wire(pr_list_item(raw(json!({})), None));
    assert_eq!(plain["reviewRequested"], false);
}

#[test]
fn conversation_entries_fall_back_to_stable_ids_and_timestamps() {
    let patch = json!({
        "comments": { "nodes": [{ "body": "hi" }, { "databaseId": 5 }] },
        "reviews": { "nodes": [{}] },
    });
    let conversation = wire(pr_conversation(raw(patch)));
    assert_eq!(conversation["comments"][0]["id"], "comment-0");
    assert_eq!(conversation["comments"][1]["id"], "5");
    assert_eq!(
        conversation["comments"][0]["createdAt"],
        "2026-01-01T00:00:00Z"
    );
    let review = &conversation["reviews"][0];
    assert_eq!(review["id"], "review-0");
    assert_eq!(review["state"], "COMMENTED");
    assert_eq!(review["submittedAt"], "2026-01-02T00:00:00Z");
}

#[test]
fn overviews_map_reviewers_labels_and_merge_methods() {
    let settings = || -> Repository {
        serde_json::from_value(json!({ "squashMergeAllowed": true, "rebaseMergeAllowed": true }))
            .unwrap()
    };
    assert_eq!(
        wire(allowed_merge_methods(&settings())),
        json!(["squash", "rebase"])
    );
    let patch = json!({
        "labels": { "nodes": [{ "name": "" }, { "name": "x", "color": "fff" }] },
        "reviewRequests": {
            "nodes": [{ "requestedReviewer": { "slug": "team" } }, { "requestedReviewer": null }],
        },
        "mergeCommit": { "oid": "abcdef0123" },
    });
    let overview = wire(pr_overview(raw(patch), &settings(), Some(3)));
    assert_eq!(overview["labels"], json!([{ "name": "x", "color": "fff" }]));
    assert_eq!(overview["reviewRequests"][0]["login"], "team");
    assert_eq!(overview["mergeCommitOid"], "abcdef0123");
    assert_eq!(overview["behindBy"], 3);
}

#[test]
fn commits_are_abbreviated_and_empty_nodes_skipped() {
    let patch = json!({ "commits": { "nodes": [
        { "commit": {
            "oid": "0123456789", "messageHeadline": "m",
            "authors": { "nodes": [{ "name": "Ann" }] },
            "author": { "user": { "login": "ann" } },
        } },
        {},
        null,
    ] } });
    let commits = wire(pr_commits(raw(patch)));
    assert_eq!(commits["commits"].as_array().unwrap().len(), 1);
    let commit = &commits["commits"][0];
    assert_eq!(commit["abbrev"], "0123456");
    assert_eq!(commit["authorName"], "Ann");
    assert_eq!(commit["authorLogin"], "ann");
}

#[test]
fn files_skip_nameless_entries_and_keep_the_limit() {
    let files: Vec<File> = serde_json::from_value(json!([
        { "filename": "a", "status": "renamed", "previous_filename": "b" },
        { "status": "added" },
        { "filename": "c", "status": "weird" },
        { "filename": "d" },
    ]))
    .unwrap();
    let files = wire(pr_files(files, 3));
    let rows: Vec<_> = files
        .as_array()
        .unwrap()
        .iter()
        .map(|file| (file["path"].clone(), file["status"].clone()))
        .collect();
    assert_eq!(
        rows,
        [
            ("a".into(), "renamed".into()),
            ("c".into(), "changed".into())
        ]
    );
}

#[test]
fn blobs_are_classified() {
    let blob = |value: Value| -> Option<Blob> { serde_json::from_value(value).unwrap() };
    assert_eq!(document(None, false), Document::Text(String::new()));
    assert_eq!(document(None, true), Document::Missing);
    assert_eq!(
        document(blob(json!({ "isTruncated": true })), true),
        Document::TooLarge
    );
    assert_eq!(
        document(blob(json!({ "text": "a\u{0}b" })), true),
        Document::Binary
    );
    assert_eq!(
        document(blob(json!({ "text": "ok" })), true),
        Document::Text("ok".into())
    );
}

#[test]
fn pull_request_searches_quote_their_values() {
    let filters = serde_json::from_value(json!({
        "author": "username", "username": "a\"b", "reviewRequested": true,
        "labels": ["x y"], "drafts": "exclude", "sort": "updated-asc",
    }))
    .unwrap();
    assert_eq!(
        pr_search(&filters),
        "is:pr is:open author:\"a\\\"b\" review-requested:@me label:\"x y\" draft:false sort:updated-asc",
    );
}

#[test]
fn check_runs_and_status_contexts_are_one_summary() {
    let runs = serde_json::from_value(json!({ "check_runs": [
        { "name": "build", "status": "completed", "conclusion": "success" },
        { "name": "lint", "status": "completed", "conclusion": "failure",
          "output": { "title": "2 problems" } },
        { "name": "test", "status": "in_progress" },
    ] }))
    .unwrap();
    let status = serde_json::from_value(json!({ "statuses": [
        { "context": "ci/legacy", "state": "error", "target_url": "https://ci.test/1" },
    ] }))
    .unwrap();
    let summary = wire(rest_checks(runs, status));
    assert_eq!(summary["total"], 4);
    assert_eq!(summary["passed"], 1);
    assert_eq!(summary["failed"], 2);
    assert_eq!(summary["pending"], 1);
}
