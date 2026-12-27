#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct CompletionItemScoreFactors {
    #[serde(serialize_with = "crate::num::f64")]
    pub lexical: f64,
    #[serde(serialize_with = "crate::num::f64")]
    pub context: f64,
    #[serde(serialize_with = "crate::num::f64")]
    pub usage: f64,
    #[serde(serialize_with = "crate::num::f64")]
    pub state: f64,
    #[serde(
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub prior: ::std::option::Option<f64>,
}

string_enum!(CompletionKind {
    Slash = "slash",
    File = "file",
    Directory = "directory",
    Launch = "launch",
    PullRequest = "pull_request",
    Issue = "issue",
    Skill = "skill",
    Tool = "tool",
    AgentProfile = "agent_profile",
    LaunchDefinition = "launch_definition",
    Subagent = "subagent",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct CompletionItem {
    #[contract(len(min = 1))]
    #[serde(
        rename = "documentId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub document_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub version: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub available: ::std::option::Option<bool>,
    #[serde(
        rename = "canDisable",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub can_disable: ::std::option::Option<bool>,
    #[serde(
        rename = "unavailableReason",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub unavailable_reason: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub status: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "scoreFactors",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub score_factors: ::std::option::Option<CompletionItemScoreFactors>,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub detail: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub info: ::std::option::Option<::std::string::String>,
    pub kind: CompletionKind,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub apply: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "displayLabel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub display_label: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "sortScore",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub sort_score: ::std::option::Option<f64>,
    #[contract(each(int, range(min = 0)))]
    #[serde(
        rename = "matchRanges",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub match_ranges: ::std::option::Option<::std::vec::Vec<(u64, u64)>>,
    #[contract(each(int, range(min = 0)))]
    #[serde(
        rename = "detailMatchRanges",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub detail_match_ranges: ::std::option::Option<::std::vec::Vec<(u64, u64)>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompletionSearchParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 512))]
    #[serde(default = "crate::defaults::d24")]
    pub q: ::std::string::String,
    #[contract(int, range(min = 1, max = 21))]
    #[serde(default = "crate::defaults::d25")]
    pub limit: u64,
}

string_enum!(CompletionGroup {
    Files = "files",
    PullRequests = "pull_requests",
    Issues = "issues",
    Skills = "skills",
    Tools = "tools",
    Agents = "agents",
    Launches = "launches",
});

string_enum!(CompletionSourceStateAction {
    OpenPullRequests = "open_pull_requests",
    OpenSettings = "open_settings",
});

string_enum!(CompletionSourceStateStatus {
    Loading = "loading",
    Fresh = "fresh",
    Stale = "stale",
    Unavailable = "unavailable",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct CompletionSourceState {
    #[contract(len(min = 1))]
    pub source: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub groups: ::std::option::Option<::std::vec::Vec<CompletionGroup>>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub action: ::std::option::Option<CompletionSourceStateAction>,
    pub status: CompletionSourceStateStatus,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub refreshing: ::std::option::Option<bool>,
    #[contract(range(min = 0))]
    #[serde(
        rename = "updatedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none",
        serialize_with = "crate::num::opt"
    )]
    pub updated_at: ::std::option::Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct CompletionSearchResultGroupsItem {
    pub group: CompletionGroup,
    #[contract(int, range(min = 0))]
    pub more: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct CompletionSearchResult {
    #[contract(int, range(min = 0))]
    pub revision: u64,
    pub items: ::std::vec::Vec<CompletionItem>,
    pub sources: ::std::vec::Vec<CompletionSourceState>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub groups: ::std::option::Option<::std::vec::Vec<CompletionSearchResultGroupsItem>>,
}

string_enum!(CompletionSelectParamsAction {
    Select = "select",
    Disable = "disable",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompletionSelectParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 4096))]
    #[serde(rename = "documentId")]
    pub document_id: ::std::string::String,
    #[contract(len(min = 1, max = 256))]
    #[serde(rename = "expectedVersion")]
    pub expected_version: ::std::string::String,
    pub action: CompletionSelectParamsAction,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct CompletionSelectResult {
    pub item: CompletionItem,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompletionChanged {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CompletionScope {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
}
