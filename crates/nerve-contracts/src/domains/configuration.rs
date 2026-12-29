#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(ConfigurationResourceKind {
    AgentPreferences = "agent-preferences",
    AgentProfile = "agent-profile",
    RuleSet = "rule-set",
    PermissionOverlay = "permission-overlay",
    LaunchCatalog = "launch-catalog",
    McpServers = "mcp-servers",
    Skill = "skill",
    PromptSuggestion = "prompt-suggestion",
    PromptTemplate = "prompt-template",
    Extension = "extension",
});

string_enum!(ConfigurationResourceScope {
    Builtin = "builtin",
    User = "user",
    Project = "project",
    Conversation = "conversation",
});

string_enum!(ConfigurationResourceState {
    Active = "active",
    Disabled = "disabled",
    Shadowed = "shadowed",
    Invalid = "invalid",
    Incompatible = "incompatible",
    NeedsReview = "needs_review",
    Declined = "declined",
});

string_enum!(ConfigurationResourceApprovalKind {
    Trust = "trust",
    Consent = "consent",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationResourceApproval {
    pub kind: ConfigurationResourceApprovalKind,
    #[contract(len(min = 1))]
    #[serde(rename = "where")]
    pub where_: ::std::string::String,
}

string_enum!(DiagnosticLevel {
    Error = "error",
    Warning = "warning",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct Diagnostic {
    pub level: DiagnosticLevel,
    #[contract(len(min = 1))]
    pub code: ::std::string::String,
    #[contract(len(min = 1))]
    pub message: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pointer: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationResource {
    pub kind: ConfigurationResourceKind,
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    pub scope: ConfigurationResourceScope,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
    pub state: ConfigurationResourceState,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub approval: ::std::option::Option<ConfigurationResourceApproval>,
    #[serde(
        rename = "shadowedBy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shadowed_by: ::std::option::Option<Source>,
    #[serde(
        rename = "previousVersionActive",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub previous_version_active: ::std::option::Option<crate::lit::True>,
    pub diagnostics: ::std::vec::Vec<Diagnostic>,
}

string_enum!(ConfigurationReviewTargetScope {
    User = "user",
    Project = "project",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationReviewTarget {
    pub kind: ConfigurationResourceKind,
    pub scope: ConfigurationReviewTargetScope,
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationReviewItem {
    #[contract(len(min = 1))]
    pub text: ::std::string::String,
    #[contract(len(min = 1, max = 32))]
    pub short: ::std::string::String,
    pub broad: bool,
    pub new: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationReviewSource {
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[contract(int, range(min = 0))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub bytes: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub script: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationReviewDetail {
    pub target: ConfigurationReviewTarget,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "kindLabel")]
    pub kind_label: ::std::string::String,
    pub state: TrustState,
    #[serde(rename = "changedSinceDecision")]
    pub changed_since_decision: bool,
    #[contract(datetime)]
    #[serde(
        rename = "changedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub changed_at: ::std::option::Option<::std::string::String>,
    pub items: ::std::vec::Vec<ConfigurationReviewItem>,
    pub sources: ::std::vec::Vec<ConfigurationReviewSource>,
    #[contract(len(min = 1))]
    pub digest: ::std::string::String,
}

string_enum!(FileDiagnosticLevel {
    Error = "error",
    Warning = "warning",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct FileDiagnostic {
    pub level: FileDiagnosticLevel,
    #[contract(len(min = 1))]
    pub code: ::std::string::String,
    #[contract(len(min = 1))]
    pub message: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub pointer: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ConfigurationAttentionParams {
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
#[contract(strict)]
pub struct ConfigurationAttentionResult {
    pub resources: ::std::vec::Vec<ConfigurationResource>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ConfigurationDecideParams {
    pub target: ConfigurationReviewTarget,
    #[contract(len(min = 1))]
    pub digest: ::std::string::String,
    pub trusted: bool,
}

pub type ConfigurationResourceDiagnosticsItemLevel = DiagnosticLevel;

pub type ConfigurationReviewTargetKind = ConfigurationResourceKind;

pub type ConfigurationReviewDetailItemsItem = ConfigurationReviewItem;

pub type ConfigurationReviewDetailSourcesItem = ConfigurationReviewSource;

pub type ConfigurationReviewParams = ConfigurationReviewTarget;

pub type ConfigurationReviewResult = ConfigurationReviewDetail;

pub type ConfigurationDecideResult = ConfigurationReviewDetail;
