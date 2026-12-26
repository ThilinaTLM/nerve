#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(PromptSuggestionSourceKind {
    Builtin = "builtin",
    User = "user",
    Project = "project",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptSuggestionSource {
    pub kind: PromptSuggestionSourceKind,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}

string_enum!(PromptSuggestionTrustStatus {
    NeedsReview = "needs_review",
    Trusted = "trusted",
    Declined = "declined",
    NotRequired = "not_required",
    Stale = "stale",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct PromptSuggestion {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub prompt: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub context: ::std::option::Option<::std::string::String>,
    #[serde(serialize_with = "crate::num::f64")]
    pub order: f64,
    pub source: PromptSuggestionSource,
    #[serde(rename = "requiresTrust")]
    pub requires_trust: bool,
    #[serde(rename = "trustStatus")]
    pub trust_status: PromptSuggestionTrustStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptSuggestionTrustRequest {
    #[contract(len(min = 1))]
    #[serde(rename = "trustId")]
    pub trust_id: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[serde(rename = "sourceKind")]
    pub source_kind: PromptSuggestionSourceKind,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(rename = "predicateHash")]
    pub predicate_hash: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptSuggestionStatus {
    #[contract(len(min = 1))]
    #[serde(
        rename = "trustId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trust_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(rename = "definitionKey")]
    pub definition_key: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[serde(rename = "sourceKind")]
    pub source_kind: PromptSuggestionSourceKind,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "requiresTrust")]
    pub requires_trust: bool,
    pub status: PromptSuggestionTrustStatus,
    pub enabled: bool,
    #[serde(rename = "defaultEnabled")]
    pub default_enabled: bool,
    #[serde(
        rename = "userEnabled",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub user_enabled: ::std::option::Option<bool>,
    #[serde(
        rename = "projectEnabled",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_enabled: ::std::option::Option<bool>,
    #[serde(
        rename = "overriddenBy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub overridden_by: ::std::option::Option<PromptSuggestionSourceKind>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "predicateHash",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub predicate_hash: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub stale: ::std::option::Option<bool>,
    #[serde(
        rename = "conditionSummary",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub condition_summary: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 2001))]
    #[serde(
        rename = "promptPreview",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub prompt_preview: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct PromptSuggestionListForProjectResult {
    pub suggestions: ::std::vec::Vec<PromptSuggestion>,
    #[serde(rename = "trustRequests")]
    pub trust_requests: ::std::vec::Vec<PromptSuggestionTrustRequest>,
    pub statuses: ::std::vec::Vec<PromptSuggestionStatus>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub diagnostics: ::std::option::Option<::std::vec::Vec<FileDiagnostic>>,
}

string_enum!(PromptSuggestionProjectFileStatus {
    Missing = "missing",
    Invalid = "invalid",
    NeedsReview = "needs_review",
    Trusted = "trusted",
    Declined = "declined",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptSuggestionProjectFile {
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub digest: ::std::option::Option<::std::string::String>,
    pub status: PromptSuggestionProjectFileStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptSuggestionProjectFileTrustParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "expectedDigest")]
    pub expected_digest: ::std::string::String,
    pub trusted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(check = "domains::suggestion_scope")]
pub struct PromptSuggestionEnabledUpdateParams {
    #[contract(len(min = 1))]
    #[serde(rename = "definitionKey")]
    pub definition_key: ::std::string::String,
    pub enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub scope: ::std::option::Option<Layer>,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(check = "domains::create_suggestion")]
pub struct PromptSuggestionCreateParams {
    pub scope: Layer,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(
        trim,
        len(min = 1, max = 64),
        regex = "^(?!-)(?!.*--)[a-z0-9]+(?:-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    pub name: ::std::string::String,
    #[contract(trim, len(min = 1, max = 80))]
    pub label: ::std::string::String,
    #[contract(trim, len(max = 1024))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
    #[contract(trim, len(min = 1, max = 100000))]
    pub prompt: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptSuggestionCreateResult {
    pub suggestion: PromptSuggestionStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptSuggestionCreatedEvent {
    #[contract(len(min = 1))]
    #[serde(rename = "definitionKey")]
    pub definition_key: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[serde(rename = "sourceKind")]
    pub source_kind: PromptSuggestionSourceKind,
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct PromptSuggestionWhen {
    #[serde(
        rename = "gitDirty",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub git_dirty: ::std::option::Option<bool>,
    #[serde(
        rename = "hasRepos",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub has_repos: ::std::option::Option<bool>,
    #[serde(
        rename = "githubAuthenticated",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub github_authenticated: ::std::option::Option<bool>,
    #[serde(
        rename = "gitAhead",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub git_ahead: ::std::option::Option<bool>,
    #[serde(
        rename = "gitBehind",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub git_behind: ::std::option::Option<bool>,
    #[serde(
        rename = "onBaseBranch",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub on_base_branch: ::std::option::Option<bool>,
    #[serde(
        rename = "hasPullRequest",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub has_pull_request: ::std::option::Option<bool>,
    #[contract(each(len(min = 1)))]
    #[serde(
        rename = "permissionRuleSets",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub permission_rule_sets: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
}

pub type PromptSuggestionListForProjectResultSuggestionsItem = PromptSuggestion;

pub type PromptSuggestionListForProjectResultTrustRequestsItem = PromptSuggestionTrustRequest;

pub type PromptSuggestionListForProjectResultTrustRequestsItemSourceKind =
    PromptSuggestionSourceKind;
