#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(GithubChecksSummaryStatus {
    Pending = "pending",
    Passing = "passing",
    Failing = "failing",
    None = "none",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubCheckRun {
    pub name: ::std::string::String,
    pub status: ::std::string::String,
    pub conclusion: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub url: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub workflow: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 500))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub summary: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub required: ::std::option::Option<bool>,
    #[serde(
        rename = "startedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub started_at: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "completedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub completed_at: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubChecksSummary {
    pub status: GithubChecksSummaryStatus,
    #[contract(int, range(min = 0))]
    pub total: u64,
    #[contract(int, range(min = 0))]
    pub passed: u64,
    #[contract(int, range(min = 0))]
    pub failed: u64,
    #[contract(int, range(min = 0))]
    pub pending: u64,
    pub runs: ::std::vec::Vec<GithubCheckRun>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPr {
    #[contract(int)]
    pub number: i64,
    pub title: ::std::string::String,
    pub url: ::std::string::String,
    pub state: ::std::string::String,
    #[serde(rename = "isDraft")]
    pub is_draft: bool,
    #[serde(rename = "headRefName")]
    pub head_ref_name: ::std::string::String,
    #[serde(rename = "baseRefName")]
    pub base_ref_name: ::std::string::String,
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
    #[serde(default)]
    pub author: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "commentCount", default = "crate::defaults::d4")]
    pub comment_count: u64,
    #[contract(int, range(min = 0))]
    #[serde(default = "crate::defaults::d5")]
    pub additions: u64,
    #[contract(int, range(min = 0))]
    #[serde(default = "crate::defaults::d6")]
    pub deletions: u64,
    #[contract(len(max = 64))]
    #[serde(rename = "headSha", default = "crate::defaults::d7")]
    pub head_sha: ::std::string::String,
    #[serde(rename = "headRepository", default)]
    pub head_repository: ::std::option::Option<::std::string::String>,
    #[serde(default)]
    pub labels: ::std::vec::Vec<::std::string::String>,
    #[serde(rename = "reviewRequested", default)]
    pub review_requested: bool,
    pub checks: GithubChecksSummary,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrCore {
    #[contract(int)]
    pub number: i64,
    pub title: ::std::string::String,
    pub url: ::std::string::String,
    pub state: ::std::string::String,
    #[serde(rename = "isDraft")]
    pub is_draft: bool,
    #[serde(rename = "headRefName")]
    pub head_ref_name: ::std::string::String,
    #[serde(rename = "baseRefName")]
    pub base_ref_name: ::std::string::String,
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
    pub author: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "commentCount", default = "crate::defaults::d8")]
    pub comment_count: u64,
    #[contract(int, range(min = 0))]
    pub additions: u64,
    #[contract(int, range(min = 0))]
    pub deletions: u64,
    #[contract(len(max = 64))]
    #[serde(rename = "headSha", default = "crate::defaults::d9")]
    pub head_sha: ::std::string::String,
    #[serde(
        rename = "headRepository",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub head_repository: ::std::option::Option<::std::option::Option<::std::string::String>>,
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(int, range(min = 0))]
    #[serde(rename = "changedFiles")]
    pub changed_files: u64,
    #[serde(rename = "headRefOid")]
    pub head_ref_oid: ::std::string::String,
    #[serde(rename = "baseRefOid")]
    pub base_ref_oid: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrComment {
    pub id: ::std::string::String,
    pub author: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "authorAvatarUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub author_avatar_url: ::std::option::Option<::std::string::String>,
    pub body: ::std::string::String,
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[serde(
        rename = "updatedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub updated_at: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub url: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrReviewSummary {
    pub id: ::std::string::String,
    pub author: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "authorAvatarUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub author_avatar_url: ::std::option::Option<::std::string::String>,
    pub state: ::std::string::String,
    pub body: ::std::string::String,
    #[serde(rename = "submittedAt")]
    pub submitted_at: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub url: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrConversation {
    pub body: ::std::string::String,
    pub comments: ::std::vec::Vec<GithubPrComment>,
    pub reviews: ::std::vec::Vec<GithubPrReviewSummary>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrLabel {
    pub name: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub color: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrReviewer {
    pub login: ::std::string::String,
    #[serde(
        rename = "avatarUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub avatar_url: ::std::option::Option<::std::string::String>,
}

string_enum!(GithubPrMergeMethod {
    Merge = "merge",
    Squash = "squash",
    Rebase = "rebase",
});

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct GithubPrMergeSettings {
    #[serde(rename = "allowedMethods")]
    pub allowed_methods: ::std::vec::Vec<GithubPrMergeMethod>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrOverview {
    pub mergeable: ::std::option::Option<::std::string::String>,
    #[serde(rename = "mergeStateStatus")]
    pub merge_state_status: ::std::option::Option<::std::string::String>,
    #[serde(rename = "reviewDecision")]
    pub review_decision: ::std::option::Option<::std::string::String>,
    #[serde(rename = "viewerCanMergeAsAdmin", default)]
    pub viewer_can_merge_as_admin: bool,
    #[contract(int, range(min = 0))]
    #[serde(rename = "behindBy")]
    pub behind_by: ::std::option::Option<u64>,
    #[serde(rename = "mergedAt", default)]
    pub merged_at: ::std::option::Option<::std::string::String>,
    #[serde(rename = "mergedBy", default)]
    pub merged_by: ::std::option::Option<::std::string::String>,
    #[serde(rename = "mergeCommitOid", default)]
    pub merge_commit_oid: ::std::option::Option<::std::string::String>,
    #[serde(rename = "closedAt", default)]
    pub closed_at: ::std::option::Option<::std::string::String>,
    pub labels: ::std::vec::Vec<GithubPrLabel>,
    #[serde(rename = "reviewRequests")]
    pub review_requests: ::std::vec::Vec<GithubPrReviewer>,
    #[serde(rename = "mergeSettings")]
    pub merge_settings: GithubPrMergeSettings,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrCommit {
    pub oid: ::std::string::String,
    pub abbrev: ::std::string::String,
    #[serde(rename = "messageHeadline")]
    pub message_headline: ::std::string::String,
    #[serde(
        rename = "authoredDate",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub authored_date: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "authorName",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub author_name: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "authorLogin",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub author_login: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub additions: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub deletions: ::std::option::Option<u64>,
}

string_enum!(GithubPrFileStatus {
    Added = "added",
    Changed = "changed",
    Copied = "copied",
    Modified = "modified",
    Removed = "removed",
    Renamed = "renamed",
    Unchanged = "unchanged",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrFile {
    pub path: ::std::string::String,
    #[serde(
        rename = "previousPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub previous_path: ::std::option::Option<::std::string::String>,
    pub status: GithubPrFileStatus,
    #[contract(int, range(min = 0))]
    pub additions: u64,
    #[contract(int, range(min = 0))]
    pub deletions: u64,
    #[contract(int, range(min = 0))]
    pub changes: u64,
}

string_enum!(GithubPrFileDiffUnavailableReason {
    ContentTooLarge = "content-too-large",
    RepositoryUnavailable = "repository-unavailable",
    ContentUnavailable = "content-unavailable",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum GithubPrFileDiff {
    #[contract(tag_at = 4)]
    #[serde(rename = "text")]
    Text {
        path: ::std::string::String,
        #[serde(
            rename = "previousPath",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        previous_path: ::std::option::Option<::std::string::String>,
        #[serde(rename = "baseRefOid")]
        base_ref_oid: ::std::string::String,
        #[serde(rename = "headRefOid")]
        head_ref_oid: ::std::string::String,
        original: ::std::string::String,
        modified: ::std::string::String,
    },
    #[contract(tag_at = 4)]
    #[serde(rename = "binary")]
    Binary {
        path: ::std::string::String,
        #[serde(
            rename = "previousPath",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        previous_path: ::std::option::Option<::std::string::String>,
        #[serde(rename = "baseRefOid")]
        base_ref_oid: ::std::string::String,
        #[serde(rename = "headRefOid")]
        head_ref_oid: ::std::string::String,
    },
    #[contract(tag_at = 4)]
    #[serde(rename = "unavailable")]
    Unavailable {
        path: ::std::string::String,
        #[serde(
            rename = "previousPath",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        previous_path: ::std::option::Option<::std::string::String>,
        #[serde(rename = "baseRefOid")]
        base_ref_oid: ::std::string::String,
        #[serde(rename = "headRefOid")]
        head_ref_oid: ::std::string::String,
        reason: GithubPrFileDiffUnavailableReason,
    },
}

string_enum!(GithubPrSyncStatus {
    Fresh = "fresh",
    Stale = "stale",
    RateLimited = "rate_limited",
    Unauthenticated = "unauthenticated",
    Unavailable = "unavailable",
    Error = "error",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrSnapshot {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    pub repo: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub revision: u64,
    pub status: GithubPrSyncStatus,
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::option::Option<::std::string::String>,
    pub truncated: bool,
    #[serde(rename = "repositoryUrl", default)]
    pub repository_url: ::std::option::Option<::std::string::String>,
    pub viewer: ::std::option::Option<::std::string::String>,
    #[serde(rename = "retryAt", default)]
    pub retry_at: ::std::option::Option<::std::string::String>,
    pub prs: ::std::vec::Vec<GithubPr>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitWorkspaceWatchSyncParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub visible: bool,
    #[contract(items(max = 4), each(len(min = 1, max = 1024)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub detail: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[contract(len(min = 1, max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub hint: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitWorkspaceWatchSyncResult {
    #[contract(int, range(min = 0))]
    pub revision: u64,
    pub degraded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitWorkspaceWatchClearParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitWorkspaceSnapshotGetParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitRepoSummary {
    #[serde(rename = "relativePath")]
    pub relative_path: ::std::string::String,
    #[serde(rename = "absDir")]
    pub abs_dir: ::std::string::String,
    pub name: ::std::string::String,
    #[serde(rename = "worktreeGroup")]
    pub worktree_group: ::std::string::String,
    #[serde(rename = "primaryWorktree")]
    pub primary_worktree: bool,
    #[serde(rename = "isRepo")]
    pub is_repo: crate::lit::True,
    #[serde(rename = "currentBranch")]
    pub current_branch: ::std::option::Option<::std::string::String>,
    pub detached: bool,
    #[contract(int)]
    pub ahead: ::std::option::Option<i64>,
    #[contract(int)]
    pub behind: ::std::option::Option<i64>,
    #[serde(rename = "hasUpstream")]
    pub has_upstream: bool,
    #[contract(int, range(min = 0))]
    #[serde(rename = "unpublishedCount")]
    pub unpublished_count: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "stashCount")]
    pub stash_count: u64,
    #[serde(rename = "hasRemote")]
    pub has_remote: bool,
    #[serde(rename = "hasGithubRemote")]
    pub has_github_remote: bool,
    #[serde(rename = "baseBranch")]
    pub base_branch: ::std::string::String,
    #[serde(rename = "onBaseBranch")]
    pub on_base_branch: bool,
    #[serde(rename = "mergedToBase")]
    pub merged_to_base: bool,
    pub dirty: bool,
    #[contract(int, range(min = 0))]
    #[serde(rename = "changeCount")]
    pub change_count: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitProjectReadError {
    pub repo: ::std::string::String,
    pub category: ::std::string::String,
    pub message: ::std::string::String,
    #[contract(len(max = 1000))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub detail: ::std::option::Option<::std::string::String>,
    pub retryable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitWorkspaceSnapshotGetResult {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub revision: u64,
    pub loaded: bool,
    #[serde(rename = "projectIsRepo")]
    pub project_is_repo: bool,
    pub summaries: ::std::vec::Vec<GitRepoSummary>,
    pub errors: ::std::vec::Vec<GitProjectReadError>,
    pub stale: bool,
    #[contract(each(len(min = 1, max = 1024)))]
    #[serde(rename = "staleRepos")]
    pub stale_repos: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitProjectFilesStatusGetParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default)]
    pub refresh: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitProjectFileStatus {
    pub path: ::std::string::String,
    #[serde(
        rename = "renamedFrom",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub renamed_from: ::std::option::Option<::std::string::String>,
    #[contract(values("M", "A", "D", "R", "C", "U", "?", "!", " "))]
    pub index: ::std::string::String,
    #[contract(values("M", "A", "D", "R", "C", "U", "?", "!", " "))]
    pub worktree: ::std::string::String,
    pub staged: bool,
    pub untracked: bool,
    pub repo: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct GitProjectFilesStatusGetResult {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stale: ::std::option::Option<bool>,
    pub files: ::std::vec::Vec<GitProjectFileStatus>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub errors: ::std::option::Option<::std::vec::Vec<GitProjectReadError>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitWorkspaceRefreshParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub repo: ::std::option::Option<::std::string::String>,
    #[serde(default = "crate::defaults::d28")]
    pub force: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitWorkspaceRefreshResult {
    #[contract(int, range(min = 0))]
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitFileStageParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default = "crate::defaults::d29")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitFileStageResult {
    pub repo: GitRepoSummary,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "workspaceRevision",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub workspace_revision: ::std::option::Option<u64>,
}

string_enum!(GitChangeArea {
    Staged = "staged",
    Unstaged = "unstaged",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitFileDiffGetParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default = "crate::defaults::d30")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    pub area: GitChangeArea,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitFileDiffGetResultVariant0 {
    pub path: ::std::string::String,
    #[serde(
        rename = "renamedFrom",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub renamed_from: ::std::option::Option<::std::string::String>,
    pub area: GitChangeArea,
    pub binary: crate::lit::False,
    pub original: ::std::string::String,
    pub modified: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitFileDiffGetResultVariant1 {
    pub path: ::std::string::String,
    #[serde(
        rename = "renamedFrom",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub renamed_from: ::std::option::Option<::std::string::String>,
    pub area: GitChangeArea,
    pub binary: crate::lit::True,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "binary")]
pub enum GitFileDiffGetResult {
    Variant0(GitFileDiffGetResultVariant0),
    Variant1(GitFileDiffGetResultVariant1),
}
impl ::std::convert::From<GitFileDiffGetResultVariant0> for GitFileDiffGetResult {
    fn from(value: GitFileDiffGetResultVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<GitFileDiffGetResultVariant1> for GitFileDiffGetResult {
    fn from(value: GitFileDiffGetResultVariant1) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitBranchesListParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default = "crate::defaults::d31")]
    pub repo: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitBranchSummary {
    pub name: ::std::string::String,
    pub current: bool,
    pub remote: bool,
    pub upstream: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct GitBranchesListResult {
    pub branches: ::std::vec::Vec<GitBranchSummary>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitBranchCreateParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default = "crate::defaults::d32")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitBranchSwitchParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default = "crate::defaults::d33")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitBranchDeleteParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default = "crate::defaults::d34")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrSnapshotGetParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    pub repo: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrWatchSyncParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    pub repo: ::std::string::String,
    pub visible: bool,
    #[serde(default)]
    pub list: bool,
    #[contract(len(min = 1, max = 255))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub branch: ::std::option::Option<::std::string::String>,
    #[contract(items(max = 50), each(int, range(gt = 0)))]
    #[serde(default)]
    pub prs: ::std::vec::Vec<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "activePr",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub active_pr: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrWatchSyncResult {
    #[contract(int)]
    pub revision: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrRefreshParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    pub repo: ::std::string::String,
    #[contract(int, range(gt = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub number: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrInitialGetResult {
    pub core: GithubPrCore,
    pub conversation: GithubPrConversation,
    pub overview: GithubPrOverview,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct GithubPrCommitsGetResult {
    pub commits: ::std::vec::Vec<GithubPrCommit>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrChecksGetResult {
    pub checks: GithubChecksSummary,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrFilesGetResult {
    pub files: ::std::vec::Vec<GithubPrFile>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "totalCount")]
    pub total_count: u64,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrMergeResult {
    #[contract(int, range(gt = 0))]
    pub number: u64,
    pub merged: bool,
    pub url: ::std::string::String,
}

string_enum!(GitOperationStartParamsVariant0Kind {
    Fetch = "fetch",
    Pull = "pull",
    Push = "push",
    Sync = "sync",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitOperationStartParamsVariant0 {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    #[serde(default = "crate::defaults::d38")]
    pub repo: ::std::string::String,
    pub kind: GitOperationStartParamsVariant0Kind,
}

string_enum!(GitOperationStartParamsVariant1Kind {
    SwitchBaseAndPull = "switchBaseAndPull",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitOperationStartParamsVariant1 {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    #[serde(default = "crate::defaults::d39")]
    pub repo: ::std::string::String,
    pub kind: GitOperationStartParamsVariant1Kind,
    #[contract(len(min = 1))]
    #[serde(
        rename = "baseBranch",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_branch: ::std::option::Option<::std::string::String>,
}

string_enum!(GitOperationStartParamsVariant2Kind {
    Checkout = "checkout",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitOperationStartParamsVariant2 {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    #[serde(default = "crate::defaults::d40")]
    pub repo: ::std::string::String,
    pub kind: GitOperationStartParamsVariant2Kind,
    #[contract(int, range(gt = 0))]
    pub number: u64,
}

string_enum!(GitOperationStartParamsVariant3Kind {
    Clone = "clone",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitOperationStartParamsVariant3 {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    #[serde(default = "crate::defaults::d41")]
    pub repo: ::std::string::String,
    pub kind: GitOperationStartParamsVariant3Kind,
    #[contract(check = "domains::clone_remote", len(min = 1, max = 4096))]
    #[serde(rename = "remoteUrl")]
    pub remote_url: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "kind")]
pub enum GitOperationStartParams {
    Variant0(GitOperationStartParamsVariant0),
    Variant1(GitOperationStartParamsVariant1),
    Variant2(GitOperationStartParamsVariant2),
    Variant3(GitOperationStartParamsVariant3),
}
impl ::std::convert::From<GitOperationStartParamsVariant0> for GitOperationStartParams {
    fn from(value: GitOperationStartParamsVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<GitOperationStartParamsVariant1> for GitOperationStartParams {
    fn from(value: GitOperationStartParamsVariant1) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<GitOperationStartParamsVariant2> for GitOperationStartParams {
    fn from(value: GitOperationStartParamsVariant2) -> Self {
        Self::Variant2(value)
    }
}
impl ::std::convert::From<GitOperationStartParamsVariant3> for GitOperationStartParams {
    fn from(value: GitOperationStartParamsVariant3) -> Self {
        Self::Variant3(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitOperationStartResult {
    #[contract(len(min = 1))]
    #[serde(rename = "operationId")]
    pub operation_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitWorktreeRemoveParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    pub repo: ::std::string::String,
    #[serde(default)]
    pub force: bool,
    #[serde(rename = "deleteBranch", default)]
    pub delete_branch: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitRepoDetailGetParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    #[serde(default = "crate::defaults::d42")]
    pub repo: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitFileChange {
    pub path: ::std::string::String,
    #[serde(
        rename = "renamedFrom",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub renamed_from: ::std::option::Option<::std::string::String>,
    #[contract(values("M", "A", "D", "R", "C", "U", "?", "!", " "))]
    pub index: ::std::string::String,
    #[contract(values("M", "A", "D", "R", "C", "U", "?", "!", " "))]
    pub worktree: ::std::string::String,
    pub staged: bool,
    pub untracked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitStashEntry {
    #[contract(int, range(min = 0))]
    pub index: u64,
    #[contract(regex = r#"^stash@\{\d+\}$"#)]
    #[serde(rename = "ref")]
    pub ref_: ::std::string::String,
    #[contract(len(min = 7, max = 128))]
    pub hash: ::std::string::String,
    pub message: ::std::string::String,
    #[serde(rename = "relativeDate")]
    pub relative_date: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitRepoDetailGetResult {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    pub repo: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub revision: u64,
    pub files: ::std::vec::Vec<GitFileChange>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "stagedCount")]
    pub staged_count: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "unstagedCount")]
    pub unstaged_count: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "untrackedCount")]
    pub untracked_count: u64,
    pub stashes: ::std::vec::Vec<GitStashEntry>,
    pub stale: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitOperationCancelParams {
    #[contract(len(min = 1))]
    #[serde(rename = "operationId")]
    pub operation_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitOperationCancelResult {
    pub accepted: bool,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

string_enum!(GitOperationBulkStartParamsKind {
    Fetch = "fetch",
    Pull = "pull",
    SwitchBaseAndPull = "switchBaseAndPull",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitOperationBulkStartParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(items(min = 1, max = 100), each(len(min = 1, max = 1024)))]
    pub repos: ::std::vec::Vec<::std::string::String>,
    pub kind: GitOperationBulkStartParamsKind,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitOperationBulkStartResult {
    #[contract(len(min = 1))]
    #[serde(rename = "operationId")]
    pub operation_id: ::std::string::String,
    #[contract(items(max = 100))]
    #[serde(rename = "childOperationIds")]
    pub child_operation_ids: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitStashCreateParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default = "crate::defaults::d43")]
    pub repo: ::std::string::String,
    pub area: GitChangeArea,
    #[contract(items(max = 10000), each(len(min = 1)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub paths: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitStashApplyParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default = "crate::defaults::d44")]
    pub repo: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub index: u64,
    #[contract(len(min = 7, max = 128))]
    #[serde(rename = "expectedHash")]
    pub expected_hash: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitWorktreeCreateParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default = "crate::defaults::d45")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub branch: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubCachedListRequest {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    #[serde(default = "crate::defaults::d62")]
    pub repo: ::std::string::String,
    #[serde(default)]
    pub refresh: bool,
}

string_enum!(GithubCacheStatus {
    Loading = "loading",
    Fresh = "fresh",
    Stale = "stale",
    Unavailable = "unavailable",
});

string_enum!(GithubIssueSummaryState {
    Open = "OPEN",
    Closed = "CLOSED",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubIssueSummary {
    #[contract(int, range(gt = 0))]
    pub number: u64,
    #[contract(len(max = 1000))]
    pub title: ::std::string::String,
    #[contract(len(max = 2048), url)]
    pub url: ::std::string::String,
    pub state: GithubIssueSummaryState,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
    #[contract(len(max = 100))]
    pub author: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubIssueListResponse {
    pub status: GithubCacheStatus,
    pub refreshing: bool,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::option::Option<::std::string::String>,
    #[contract(items(max = 100))]
    pub issues: ::std::vec::Vec<GithubIssueSummary>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct GithubPrCachedListResponseResult {
    #[contract(items(max = 100))]
    pub prs: ::std::vec::Vec<GithubPr>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrCachedListResponse {
    pub status: GithubCacheStatus,
    pub refreshing: bool,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::option::Option<::std::string::String>,
    pub result: ::std::option::Option<GithubPrCachedListResponseResult>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubStatusResponse {
    pub available: bool,
    pub authenticated: bool,
    pub login: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrExpectRequest {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    pub repo: ::std::string::String,
    #[contract(len(min = 1, max = 255))]
    pub branch: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrAck {
    pub accepted: bool,
}

string_enum!(GithubPrListFiltersAuthor {
    Any = "any",
    Me = "me",
    Username = "username",
});

string_enum!(GithubPrListFiltersDrafts {
    Include = "include",
    Exclude = "exclude",
    Only = "only",
});

string_enum!(GithubPrListFiltersSort {
    UpdatedDesc = "updated-desc",
    UpdatedAsc = "updated-asc",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(check = "domains::pr_filters")]
pub struct GithubPrListFilters {
    #[serde(default = "crate::defaults::d64")]
    pub author: GithubPrListFiltersAuthor,
    #[contract(trim, len(min = 1, max = 100))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub username: ::std::option::Option<::std::string::String>,
    #[serde(rename = "reviewRequested", default)]
    pub review_requested: bool,
    #[serde(default = "crate::defaults::d65")]
    pub drafts: GithubPrListFiltersDrafts,
    #[contract(trim, len(max = 256))]
    #[serde(default = "crate::defaults::d66")]
    pub title: ::std::string::String,
    #[contract(trim, len(min = 1, max = 255))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub head: ::std::option::Option<::std::string::String>,
    #[contract(
        items(max = 20),
        check = "domains::unique_strings",
        each(trim, len(min = 1, max = 100))
    )]
    #[serde(default)]
    pub labels: ::std::vec::Vec<::std::string::String>,
    #[serde(default = "crate::defaults::d67")]
    pub sort: GithubPrListFiltersSort,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct GithubPrListResponse {
    pub prs: ::std::vec::Vec<GithubPr>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct CreateBranchRequest {
    #[serde(default = "crate::defaults::d74")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct CreateWorktreeRequest {
    #[serde(default = "crate::defaults::d75")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub branch: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct DeleteBranchRequest {
    #[serde(default = "crate::defaults::d76")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitDiscoveryResponse {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stale: ::std::option::Option<bool>,
    #[serde(rename = "projectIsRepo")]
    pub project_is_repo: bool,
    pub repos: ::std::vec::Vec<GitRepoSummary>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub errors: ::std::option::Option<::std::vec::Vec<GitProjectReadError>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitFileActionRequest {
    #[serde(default = "crate::defaults::d77")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitFileDiffRequest {
    #[serde(default = "crate::defaults::d78")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    pub area: GitChangeArea,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitMutationResponse {
    pub repo: GitRepoSummary,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitRecentCommit {
    pub hash: ::std::string::String,
    pub subject: ::std::string::String,
    #[serde(rename = "relativeDate")]
    pub relative_date: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitOverviewResponse {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stale: ::std::option::Option<bool>,
    pub repo: GitRepoSummary,
    #[serde(rename = "baseBranch")]
    pub base_branch: ::std::string::String,
    #[serde(rename = "onBaseBranch")]
    pub on_base_branch: bool,
    pub files: ::std::vec::Vec<GitFileChange>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "stagedCount")]
    pub staged_count: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "unstagedCount")]
    pub unstaged_count: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "untrackedCount")]
    pub untracked_count: u64,
    #[serde(rename = "recentCommits")]
    pub recent_commits: ::std::vec::Vec<GitRecentCommit>,
    pub stashes: ::std::vec::Vec<GitStashEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitRemoteOpRequest {
    #[serde(default = "crate::defaults::d79")]
    pub repo: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitStashCreateRequest {
    #[serde(default = "crate::defaults::d80")]
    pub repo: ::std::string::String,
    pub area: GitChangeArea,
    #[contract(items(max = 10000), each(len(min = 1)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub paths: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GitStashTargetRequest {
    #[serde(default = "crate::defaults::d81")]
    pub repo: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub index: u64,
    #[contract(len(min = 7, max = 128))]
    #[serde(rename = "expectedHash")]
    pub expected_hash: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrCheckoutResponse {
    pub repo: GitRepoSummary,
    #[contract(int)]
    pub number: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrFileDiffRequest {
    #[serde(default = "crate::defaults::d82")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "previousPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub previous_path: ::std::option::Option<::std::string::String>,
    pub status: GithubPrFileStatus,
    #[contract(len(min = 7))]
    #[serde(rename = "expectedBaseRefOid")]
    pub expected_base_ref_oid: ::std::string::String,
    #[contract(len(min = 7))]
    #[serde(rename = "expectedHeadRefOid")]
    pub expected_head_ref_oid: ::std::string::String,
    #[contract(len(min = 3))]
    #[serde(
        rename = "expectedHeadRepository",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub expected_head_repository: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrHeadSummary {
    #[contract(int, range(gt = 0))]
    pub number: u64,
    pub url: ::std::string::String,
    #[serde(rename = "headRefName")]
    pub head_ref_name: ::std::string::String,
    #[serde(rename = "headRepository")]
    pub head_repository: ::std::option::Option<::std::string::String>,
    #[serde(rename = "isDraft")]
    pub is_draft: bool,
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrHeadsResponse {
    pub repository: ::std::string::String,
    pub prs: ::std::vec::Vec<GithubPrHeadSummary>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrListRequest {
    #[serde(default = "crate::defaults::d83")]
    pub repo: ::std::string::String,
    #[contract(check = "domains::pr_filters")]
    #[serde(default = "crate::defaults::d84")]
    pub filters: GithubPrListFilters,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrMergeRequest {
    #[serde(default = "crate::defaults::d85")]
    pub repo: ::std::string::String,
    pub method: GithubPrMergeMethod,
    #[contract(len(min = 7))]
    #[serde(rename = "expectedHeadOid")]
    pub expected_head_oid: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct RemoveWorktreeRequest {
    #[contract(len(min = 1))]
    pub repo: ::std::string::String,
    #[serde(default)]
    pub force: bool,
    #[serde(rename = "deleteBranch", default)]
    pub delete_branch: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SwitchBranchRequest {
    #[serde(default = "crate::defaults::d86")]
    pub repo: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
}

pub type GithubChecksSummaryRunsItem = GithubCheckRun;

pub type GithubPrConversationCommentsItem = GithubPrComment;

pub type GithubPrConversationReviewsItem = GithubPrReviewSummary;

pub type GithubPrOverviewLabelsItem = GithubPrLabel;

pub type GithubPrSnapshotStatus = GithubPrSyncStatus;

pub type GitWorkspaceSnapshotGetResultSummariesItem = GitRepoSummary;

pub type GitWorkspaceSnapshotGetResultErrorsItem = GitProjectReadError;

pub type GitFileDiffGetParamsArea = GitChangeArea;

pub type GitBranchesListResultBranchesItem = GitBranchSummary;

pub type GitRepoDetailGetResultStashesItem = GitStashEntry;

pub type GitStashCreateParamsArea = GitChangeArea;

pub type GithubIssueListParams = GithubCachedListRequest;

pub type GithubIssueListResult = GithubIssueListResponse;

pub type GithubPrCachedListResult = GithubPrCachedListResponse;

pub type GithubStatusGetResult = GithubStatusResponse;

pub type GithubPrExpectParams = GithubPrExpectRequest;

pub type GithubPrExpectResult = GithubPrAck;

pub type GithubPrListResult = GithubPrListResponse;

pub type GitWorkspaceWatchClearResult = GitWorkspaceWatchSyncResult;

pub type GitFileUnstageParams = GitFileStageParams;

pub type GitFileUnstageResult = GitFileStageResult;

pub type GitFileDiscardParams = GitFileStageParams;

pub type GitFileDiscardResult = GitFileStageResult;

pub type GitBranchCreateResult = GitFileStageResult;

pub type GitBranchSwitchResult = GitFileStageResult;

pub type GitBranchDeleteResult = GitFileStageResult;

pub type GithubPrSnapshotGetResult = GithubPrSnapshot;

pub type GithubPrWatchClearParams = GithubPrSnapshotGetParams;

pub type GithubPrWatchClearResult = GithubPrWatchSyncResult;

pub type GithubPrRefreshResult = GithubPrSnapshot;

pub type GithubPrCoreGetResult = GithubPrCore;

pub type GithubPrConversationGetResult = GithubPrConversation;

pub type GithubPrOverviewGetResult = GithubPrOverview;

pub type GithubPrFileDiffGetResult = GithubPrFileDiff;

pub type GitWorktreeRemoveResult = GitFileStageResult;

pub type GitStashCreateResult = GitFileStageResult;

pub type GitStashApplyResult = GitFileStageResult;

pub type GitStashDropParams = GitStashApplyParams;

pub type GitStashDropResult = GitFileStageResult;

pub type GitWorktreeCreateResult = GitFileStageResult;

pub type GithubPrCachedListParams = GithubCachedListRequest;
