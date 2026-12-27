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
