#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "strategy")]
pub enum PruneProjectConversationsRequest {
    #[serde(rename = "olderThanDays")]
    OlderThanDays {
        #[contract(int, range(gt = 0, max = 3650))]
        #[serde(rename = "olderThanDays")]
        older_than_days: u64,
    },
    #[serde(rename = "keepLatest")]
    KeepLatest {
        #[contract(int, range(min = 0, max = 10000))]
        #[serde(rename = "keepLatest")]
        keep_latest: u64,
    },
    #[serde(rename = "completed")]
    Completed,
}

string_enum!(ProjectConfigurationIssueClassification {
    Migrated = "migrated",
    Corrupted = "corrupted",
    Incompatible = "incompatible",
    Legacy = "legacy",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectConfigurationIssue {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "type")]
    pub type_: ::std::string::String,
    pub label: ::std::string::String,
    #[serde(rename = "resetDescription")]
    pub reset_description: ::std::string::String,
    #[contract(check = "domains::absolute_path")]
    pub path: ::std::string::String,
    pub classification: ProjectConfigurationIssueClassification,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub files: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    pub message: ::std::string::String,
    #[serde(rename = "resetOffered")]
    pub reset_offered: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectConfigurationHealthResult {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub issues: ::std::vec::Vec<ProjectConfigurationIssue>,
}

string_enum!(ProjectEditor {
    Vscode = "vscode",
    Zed = "zed",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct OpenProjectInEditorResponse {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub editor: ProjectEditor,
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct OpenProjectInTerminalResponse {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    pub dir: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectRecord {
    #[contract(starts_with = "proj_")]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[contract(len(min = 1))]
    pub dir: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ProjectPermissions {
    pub version: crate::lit::Int<2>,
    #[contract(items(max = 256), check = "permissions::unique_exceptions")]
    pub exceptions: ::std::vec::Vec<PermissionException>,
}

string_enum!(PruneStrategy {
    OlderThanDays = "olderThanDays",
    KeepLatest = "keepLatest",
    Completed = "completed",
});

string_enum!(ResolveProjectConfigurationRemoveLegacyType {
    LegacyFiles = "legacy-files",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "action")]
pub enum ResolveProjectConfiguration {
    #[serde(rename = "reload")]
    Reload {
        #[serde(rename = "type")]
        type_: ::std::string::String,
    },
    #[serde(rename = "remove-legacy")]
    RemoveLegacy {
        #[serde(rename = "type")]
        type_: ResolveProjectConfigurationRemoveLegacyType,
        confirmed: crate::lit::True,
    },
    #[serde(rename = "reset")]
    Reset {
        #[serde(rename = "type")]
        type_: ::std::string::String,
        confirmed: crate::lit::True,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct CreateProjectRequest {
    #[contract(len(min = 1))]
    pub dir: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct OpenProjectInEditorRequest {
    pub editor: ProjectEditor,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct OpenProjectInTerminalRequest {
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
}

string_enum!(PruneProjectConversationSkippedReason {
    ActiveAgent = "active_agent",
    ActiveLaunch = "active_launch",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PruneProjectConversationsSummary {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub strategy: PruneStrategy,
    #[contract(int, range(min = 0))]
    #[serde(rename = "removedConversationCount")]
    pub removed_conversation_count: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "removedLaunchCount")]
    pub removed_launch_count: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "skippedActiveAgentCount")]
    pub skipped_active_agent_count: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "skippedActiveLaunchCount")]
    pub skipped_active_launch_count: u64,
}

pub type ProjectOpenEditorResult = OpenProjectInEditorResponse;

pub type ProjectOpenTerminalResult = OpenProjectInTerminalResponse;

pub type ProjectConfigurationResolveResult = ProjectConfigurationHealthResult;
