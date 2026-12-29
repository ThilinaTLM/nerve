use nerve_contracts::{GithubPrFileDiffGetParams, GithubPrMergeMethod};
use serde_json::{Value, json};

use super::*;
use crate::github::test_server::{Server, answer};

fn fixture(server: &Server) -> Fixture {
    let f = Fixture::new();
    git(
        &f.repo,
        &["remote", "add", "hub", "https://github.com/o/r.git"],
    );
    rewire(f, server)
}

/// The same repository with a service that reads from `server`.
fn rewire(mut f: Fixture, server: &Server) -> Fixture {
    let project = f.service.project("p").expect("project");
    let launch = ReaderLaunch {
        program: "false".to_string(),
        args: Vec::new(),
    };
    f.service = GitService::with_github(
        Arc::new(One(project)),
        GitLanes::default(),
        launch,
        GitObservers::default(),
        server.api(),
    );
    f
}

fn pull(extra: Value) -> Value {
    let mut pull = json!({
        "number": 4, "title": "T", "url": "https://github.com/o/r/pull/4", "state": "OPEN",
        "isDraft": false, "headRefName": "topic", "baseRefName": "main",
        "headRefOid": "head", "baseRefOid": "base", "updatedAt": "u", "createdAt": "c",
    });
    let fields = pull.as_object_mut().expect("object");
    fields.extend(extra.as_object().expect("object").clone());
    pull
}

#[tokio::test]
async fn the_initial_read_maps_core_conversation_and_overview() {
    let data = json!({ "data": { "repository": {
        "squashMergeAllowed": true,
        "pullRequest": pull(json!({
            "body": "B", "mergeable": "MERGEABLE",
            "comments": { "nodes": [null, { "databaseId": 7, "body": "hi" }] },
            "labels": { "nodes": [{ "name": "bug", "color": "f00" }, { "name": "" }] },
            "reviewRequests": { "nodes": [{ "requestedReviewer": { "slug": "team" } }] },
        })),
    } } });
    let server = Server::start(vec![answer(200, data), answer(200, r#"{"behind_by":3}"#)]).await;
    let f = fixture(&server);
    let initial = f
        .service
        .pr_initial(&f.ctx, "p", ".", 4)
        .await
        .expect("read");
    assert_eq!(initial.core.head_sha, "head");
    assert_eq!(initial.conversation.body, "B");
    assert_eq!(initial.conversation.comments[0].id, "7");
    assert_eq!(initial.conversation.comments[0].created_at, "c");
    assert_eq!(initial.overview.behind_by, Some(3));
    assert_eq!(initial.overview.labels.len(), 1);
    assert_eq!(initial.overview.review_requests[0].login, "team");
    assert_eq!(
        initial.overview.merge_settings.allowed_methods,
        [GithubPrMergeMethod::Squash]
    );
    assert!(server.requests()[1].starts_with("GET /repos/o/r/compare/base...head "));
}

#[tokio::test]
async fn issues_are_read_with_their_marks_and_searched_in_the_repository() {
    let raw = json!({
        "number": 7, "title": "T", "url": "https://github.com/o/r/issues/7", "state": "CLOSED",
        "stateReason": "COMPLETED", "createdAt": "c", "updatedAt": "u", "body": "B",
        "author": { "login": "ann", "avatarUrl": "a" }, "commentCount": { "totalCount": 120 },
        "comments": { "nodes": [{ "id": "x", "body": "hi", "createdAt": "d" }] },
        "labels": { "nodes": [{ "name": "bug", "color": "f00" }] },
        "assignees": { "nodes": [{ "login": "bo" }] },
        "milestone": { "title": "M" },
        "closedByPullRequestsReferences": { "nodes": [pull(json!({}))] },
    });
    let list = json!({ "data": { "viewer": { "login": "me" }, "repository": {
        "hasIssuesEnabled": true, "issues": { "totalCount": 101, "nodes": [raw, null] },
    } } });
    let server = Server::start(vec![
        answer(200, list),
        answer(200, json!({ "data": { "repository": { "issue": raw } } })),
        answer(200, json!({ "data": { "search": { "nodes": [raw] } } })),
        answer(200, json!({ "data": { "repository": { "issue": null } } })),
    ])
    .await;
    let f = fixture(&server);
    let listed = f.service.open_issues(&f.ctx, "p", ".").await;
    let listed = listed.expect("a list");
    assert_eq!((listed.issues.len(), listed.truncated), (1, true));
    assert_eq!((listed.viewer.as_str(), listed.disabled), ("me", false));
    let detail = f
        .service
        .issue(&f.ctx, "p", ".", 7)
        .await
        .expect("an issue");
    assert_eq!(detail.issue, listed.issues[0]);
    assert_eq!(detail.issue.pulls[0].number, 4);
    assert_eq!(detail.issue.assignees[0].login, "bo");
    assert_eq!(detail.issue.comment_count, 120);
    assert_eq!((detail.body.as_str(), detail.comments.len()), ("B", 1));
    let text = "x\" repo:a/b";
    let found = f.service.search_issues(&f.ctx, "p", ".", text).await;
    assert_eq!(found.expect("found").len(), 1);
    assert!(
        server.requests()[2]
            .contains(r#"repo:o/r is:issue is:open sort:updated-desc \"x\" \"repo:a/b\""#)
    );
    let missing = f.service.issue(&f.ctx, "p", ".", 8).await;
    assert_eq!(code(missing), "GH_NOT_FOUND");
}

#[tokio::test]
async fn files_stop_at_a_short_page_and_merge_checks_the_method() {
    let file = json!({ "filename": "a", "status": "renamed", "previous_filename": "b" });
    let settings = json!({ "data": { "repository": { "mergeCommitAllowed": true } } });
    let mut detail = answer(200, r#"{"changed_files":5}"#);
    detail.path = "/pulls/4 ";
    let mut page = answer(200, json!([file]));
    page.path = "/files?";
    let server = Server::start(vec![
        detail,
        page,
        answer(200, settings.clone()),
        answer(200, settings),
        answer(200, r#"{"merged":true}"#),
    ])
    .await;
    let f = fixture(&server);
    let files = f
        .service
        .pr_files(&f.ctx, "p", ".", 4)
        .await
        .expect("files");
    assert_eq!((files.total_count, files.files.len()), (5, 1));
    assert!(files.truncated);
    let refused = f
        .service
        .merge_pr(&f.ctx, "p", ".", 4, GithubPrMergeMethod::Rebase, "head")
        .await;
    assert_eq!(code(refused), "GH_PR_MERGE_METHOD_DISABLED");
    let merged = f
        .service
        .merge_pr(&f.ctx, "p", ".", 4, GithubPrMergeMethod::Merge, "head")
        .await
        .expect("merged");
    assert_eq!(merged.url, "https://github.com/o/r/pull/4");
    let last = server.requests().pop().expect("request");
    assert!(last.starts_with("PUT /repos/o/r/pulls/4/merge "));
    assert!(last.contains(r#""sha":"head""#));
}

#[tokio::test]
async fn a_changed_pull_request_refuses_its_file_diff() {
    let data = json!({ "data": { "repository": { "pullRequest": {
        "baseRefOid": "base", "headRefOid": "other", "headRepository": { "nameWithOwner": "o/r" },
    } } } });
    let server = Server::start(vec![answer(200, data)]).await;
    let f = fixture(&server);
    let input: GithubPrFileDiffGetParams = serde_json::from_value(json!({
        "projectId": "p", "repo": ".", "number": 4, "path": "a", "status": "modified",
        "expectedBaseRefOid": "base", "expectedHeadRefOid": "head",
        "expectedHeadRepository": "o/r",
    }))
    .expect("params");
    assert_eq!(
        code(f.service.pr_file_diff(&f.ctx, &input).await),
        "GH_PR_UPDATED"
    );
}

#[tokio::test]
async fn summaries_batch_numbers_and_branches_and_report_truncation() {
    let row = pull(json!({
        "labels": { "nodes": [{ "name": "bug" }] },
        "reviewRequests": { "nodes": [{ "requestedReviewer": { "login": "me" } }] },
    }));
    let open = json!({ "data": { "viewer": { "login": "me" }, "repository": {
        "pullRequests": { "totalCount": 101, "nodes": [row.clone()] },
    } } });
    let chosen = json!({ "data": { "viewer": { "login": "x" }, "repository": {
        "pr4": row.clone(), "pr5": null, "branch0": { "nodes": [row] },
    } } });
    let server = Server::start(vec![answer(200, open), answer(200, chosen)]).await;
    let f = fixture(&server);
    let found = f
        .service
        .fetch_pr_summaries(&f.ctx, "p", ".", None, &[])
        .await
        .expect("open");
    assert!(found.truncated && found.prs[0].review_requested);
    assert_eq!(found.prs[0].labels, ["bug"]);
    let found = f
        .service
        .fetch_pr_summaries(&f.ctx, "p", ".", Some(&[4, 5]), &["topic".to_string()])
        .await
        .expect("chosen");
    assert_eq!(found.prs.len(), 2);
    assert!(!found.truncated && !found.prs[0].review_requested);
    assert!(server.requests()[1].contains(r#"headRefName: \"topic\""#));
}

/// A pull request head in `origin`, and a GitHub remote that fetches from it
/// through a stand-in for `ssh`.
#[cfg(unix)]
fn pull_head(f: &Fixture, repository: &str) -> String {
    let origin = f.root.path().join("origin.git");
    let script = f.root.path().join("ssh.sh");
    std::fs::write(
        &script,
        format!("exec git-upload-pack '{}'\n", origin.display()),
    )
    .expect("script");
    let command = format!("sh '{}'", script.display());
    git(&f.repo, &["config", "core.sshCommand", &command]);
    git(&f.repo, &["config", "ssh.variant", "simple"]);
    git(
        &f.repo,
        &["remote", "set-url", "hub", "git@github.com:o/r.git"],
    );
    let other = f.root.path().join("other");
    git(
        f.root.path(),
        &["clone", "-q", &origin.to_string_lossy(), "other"],
    );
    std::fs::write(other.join(repository), "pr\n").expect("write");
    git(&other, &["add", "."]);
    git(&other, &["commit", "-qm", "pr"]);
    git(&other, &["push", "-q", "origin", "HEAD:refs/pull/4/head"]);
    git(&other, &["rev-parse", "HEAD"])
}

#[cfg(unix)]
fn head_answer(oid: &str, repository: Option<&str>) -> crate::github::test_server::Answer {
    answer(
        200,
        json!({ "data": { "repository": { "pullRequest": {
            "headRefName": "topic", "headRefOid": oid,
            "headRepository": repository.map(|name| json!({ "nameWithOwner": name })),
        } } } }),
    )
}

#[cfg(unix)]
#[tokio::test]
async fn checking_out_a_pull_request_keeps_its_branch_name_and_no_divergence() {
    let server = Server::start(Vec::new()).await;
    let f = fixture(&server);
    let oid = pull_head(&f, "pr.txt");
    let server = Server::start(vec![head_answer(&oid, None), head_answer(&oid, None)]).await;
    let f = rewire(f, &server);
    let checked = f
        .service
        .checkout_pr(&f.ctx, "p", ".", 4)
        .await
        .expect("checkout");
    assert_eq!(checked.number, 4);
    assert_eq!(checked.repo.current_branch.as_deref(), Some("topic"));
    assert_eq!(git(&f.repo, &["rev-parse", "HEAD"]), oid);

    git(&f.repo, &["switch", "-q", "main"]);
    git(&f.repo, &["branch", "-qf", "topic", "main"]);
    f.write("own.txt", "o\n");
    git(&f.repo, &["switch", "-q", "topic"]);
    git(&f.repo, &["add", "own.txt"]);
    git(&f.repo, &["commit", "-qm", "own"]);
    let diverged = f.service.checkout_pr(&f.ctx, "p", ".", 4).await;
    assert_eq!(code(diverged), "GIT_BRANCH_DIVERGED");
}

#[cfg(unix)]
#[tokio::test]
async fn a_matching_fork_branch_is_preferred_to_the_pull_ref() {
    let server = Server::start(Vec::new()).await;
    let f = fixture(&server);
    let oid = pull_head(&f, "pr.txt");
    git(
        &f.repo,
        &["remote", "add", "fork", "git@github.com:contributor/r.git"],
    );
    git(&f.repo, &["fetch", "-q", "hub", "refs/pull/4/head"]);
    git(&f.repo, &["update-ref", "refs/remotes/fork/topic", &oid]);
    let server = Server::start(vec![head_answer(&oid, Some("contributor/r"))]).await;
    let f = rewire(f, &server);
    f.service
        .checkout_pr(&f.ctx, "p", ".", 4)
        .await
        .expect("checkout");
    assert_eq!(
        git(&f.repo, &["rev-parse", "--abbrev-ref", "topic@{upstream}"]),
        "fork/topic"
    );
}
