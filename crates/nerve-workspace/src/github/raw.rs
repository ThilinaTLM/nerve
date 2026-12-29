//! The answers of GitHub, as far as they are read. Every field may be missing.

use serde::Deserialize;
use serde_json::Value;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Author {
    pub login: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Default, Deserialize)]
pub struct Nodes<T> {
    pub nodes: Option<Vec<Option<T>>>,
}

impl<T> Nodes<T> {
    pub fn list(connection: Option<Self>) -> impl Iterator<Item = T> {
        connection
            .and_then(|connection| connection.nodes)
            .unwrap_or_default()
            .into_iter()
            .flatten()
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NameWithOwner {
    pub name_with_owner: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Total {
    pub total_count: Option<u64>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Comment {
    pub id: Option<Value>,
    pub database_id: Option<Value>,
    pub author: Option<Author>,
    pub body: Option<String>,
    pub state: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub submitted_at: Option<String>,
    pub url: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Label {
    pub name: Option<String>,
    pub color: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Reviewer {
    pub login: Option<String>,
    pub slug: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReviewRequest {
    pub requested_reviewer: Option<Reviewer>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Login {
    pub login: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct User {
    pub user: Option<Login>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct CommitAuthor {
    pub name: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Commit {
    pub oid: String,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    pub author: Option<User>,
    pub message_headline: Option<String>,
    pub authored_date: Option<String>,
    pub authors: Option<Nodes<CommitAuthor>>,
    pub status_check_rollup: Option<Rollup>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Rollup {
    pub contexts: Option<Contexts>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Contexts {
    pub nodes: Option<Vec<Value>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct CommitNode {
    pub commit: Option<Commit>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MergeCommit {
    pub abbreviated_oid: Option<String>,
    pub oid: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PullRequest {
    pub number: i64,
    pub title: String,
    pub url: String,
    pub state: String,
    pub is_draft: bool,
    pub head_ref_name: String,
    pub base_ref_name: String,
    pub head_ref_oid: Option<String>,
    pub base_ref_oid: Option<String>,
    pub head_repository: Option<NameWithOwner>,
    pub updated_at: String,
    pub created_at: String,
    pub body: Option<String>,
    pub author: Option<Author>,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    pub changed_files: Option<u64>,
    pub mergeable: Option<String>,
    pub merge_state_status: Option<String>,
    pub review_decision: Option<String>,
    pub viewer_can_merge_as_admin: Option<bool>,
    pub merged_at: Option<String>,
    pub closed_at: Option<String>,
    pub merged_by: Option<Login>,
    pub merge_commit: Option<MergeCommit>,
    pub comment_count: Option<Total>,
    pub comments: Option<Nodes<Comment>>,
    pub reviews: Option<Nodes<Comment>>,
    pub labels: Option<Nodes<Label>>,
    pub review_requests: Option<Nodes<ReviewRequest>>,
    pub commits: Option<Nodes<CommitNode>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Milestone {
    pub title: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub state: String,
    pub state_reason: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub body: Option<String>,
    pub author: Option<Author>,
    pub comment_count: Option<Total>,
    pub comments: Option<Nodes<Comment>>,
    pub labels: Option<Nodes<Label>>,
    pub assignees: Option<Nodes<Reviewer>>,
    pub milestone: Option<Milestone>,
    pub closed_by_pull_requests_references: Option<Nodes<PullRequest>>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Repository {
    pub merge_commit_allowed: Option<bool>,
    pub squash_merge_allowed: Option<bool>,
    pub rebase_merge_allowed: Option<bool>,
    pub pull_request: Option<PullRequest>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Blob {
    pub byte_size: Option<u64>,
    pub is_binary: Option<bool>,
    pub is_truncated: Option<bool>,
    pub text: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct File {
    pub filename: Option<String>,
    pub previous_filename: Option<String>,
    pub status: Option<String>,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    pub changes: Option<u64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct CheckRunApp {
    pub name: Option<String>,
    pub slug: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct CheckRunOutput {
    pub title: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct CheckRun {
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub html_url: Option<String>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub app: Option<CheckRunApp>,
    pub output: Option<CheckRunOutput>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct CheckRuns {
    pub check_runs: Vec<CheckRun>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Status {
    pub context: String,
    pub state: String,
    pub target_url: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct CombinedStatus {
    pub statuses: Vec<Status>,
}
