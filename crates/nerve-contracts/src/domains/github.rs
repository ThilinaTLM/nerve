#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrInitialGetParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default = "crate::defaults::d35")]
    pub repo: ::std::string::String,
    #[contract(int, range(gt = 0))]
    pub number: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrFileDiffGetParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default = "crate::defaults::d36")]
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
    #[contract(int, range(gt = 0))]
    pub number: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrMergeParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default = "crate::defaults::d37")]
    pub repo: ::std::string::String,
    pub method: GithubPrMergeMethod,
    #[contract(len(min = 7))]
    #[serde(rename = "expectedHeadOid")]
    pub expected_head_oid: ::std::string::String,
    #[contract(int, range(gt = 0))]
    pub number: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubPrListParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(default = "crate::defaults::d63")]
    pub repo: ::std::string::String,
    #[contract(check = "domains::pr_filters")]
    #[serde(default = "crate::defaults::d68")]
    pub filters: GithubPrListFilters,
}

pub type GithubPrCoreGetParams = GithubPrInitialGetParams;

pub type GithubPrConversationGetParams = GithubPrInitialGetParams;

pub type GithubPrOverviewGetParams = GithubPrInitialGetParams;

pub type GithubPrCommitsGetParams = GithubPrInitialGetParams;

pub type GithubPrChecksGetParams = GithubPrInitialGetParams;

pub type GithubPrFilesGetParams = GithubPrInitialGetParams;

pub type GithubStatusGetParams = GitBranchesListParams;

/// A pull request that closes an issue when it is merged, or did.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(rename_all = "camelCase")]
pub struct GithubIssuePull {
    #[contract(int, range(gt = 0))]
    pub number: u64,
    pub title: ::std::string::String,
    pub url: ::std::string::String,
    pub state: ::std::string::String,
    pub is_draft: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(rename_all = "camelCase")]
pub struct GithubIssue {
    #[contract(int, range(gt = 0))]
    pub number: u64,
    pub title: ::std::string::String,
    pub url: ::std::string::String,
    /// `OPEN` or `CLOSED`.
    pub state: ::std::string::String,
    /// Why it was closed: `COMPLETED`, `NOT_PLANNED` or `DUPLICATE`.
    #[serde(default)]
    pub state_reason: ::std::option::Option<::std::string::String>,
    pub created_at: ::std::string::String,
    pub updated_at: ::std::string::String,
    #[serde(default)]
    pub author: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    pub comment_count: u64,
    #[serde(default)]
    pub labels: ::std::vec::Vec<GithubPrLabel>,
    #[serde(default)]
    pub assignees: ::std::vec::Vec<GithubPrReviewer>,
    #[serde(default)]
    pub milestone: ::std::option::Option<::std::string::String>,
    #[serde(default)]
    pub pulls: ::std::vec::Vec<GithubIssuePull>,
}

/// One issue with its text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(rename_all = "camelCase")]
pub struct GithubIssueGetResult {
    pub issue: GithubIssue,
    pub body: ::std::string::String,
    #[serde(default)]
    pub author_avatar_url: ::std::option::Option<::std::string::String>,
    /// The newest, oldest first; `commentCount` counts all.
    pub comments: ::std::vec::Vec<GithubPrComment>,
}

pub type GithubIssueGetParams = GithubPrInitialGetParams;

/// The open issues of one repository, as last read.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubIssueSnapshot {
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
    /// There are more open issues than were read.
    pub truncated: bool,
    /// The repository has issues switched off.
    pub disabled: bool,
    #[serde(rename = "repositoryUrl", default)]
    pub repository_url: ::std::option::Option<::std::string::String>,
    pub viewer: ::std::option::Option<::std::string::String>,
    #[serde(rename = "retryAt", default)]
    pub retry_at: ::std::option::Option<::std::string::String>,
    /// The most recently updated first.
    pub issues: ::std::vec::Vec<GithubIssue>,
}

pub type GithubIssueSnapshotGetParams = GithubPrSnapshotGetParams;

pub type GithubIssueSnapshotGetResult = GithubIssueSnapshot;

pub type GithubIssueRefreshParams = GithubPrSnapshotGetParams;

pub type GithubIssueRefreshResult = GithubIssueSnapshot;

pub type GithubIssueWatchSyncParams = GithubPrSnapshotGetParams;

pub type GithubIssueWatchSyncResult = GithubPrWatchSyncResult;

pub type GithubIssueWatchClearParams = GithubPrSnapshotGetParams;

pub type GithubIssueWatchClearResult = GithubPrWatchSyncResult;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubIssueSearchParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1, max = 1024))]
    pub repo: ::std::string::String,
    #[contract(len(min = 1, max = 200))]
    pub text: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct GithubIssueSearchResult {
    pub issues: ::std::vec::Vec<GithubIssue>,
}
