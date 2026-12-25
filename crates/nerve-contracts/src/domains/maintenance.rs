#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(MaintenanceOperationKind {
    StorageCleanup = "storage_cleanup",
    PruneConversations = "prune_conversations",
    DeleteProject = "delete_project",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum MaintenanceRequest {
    #[serde(rename = "storage_cleanup")]
    StorageCleanup {
        #[contract(custom)]
        parameters: StorageCleanupRequest,
    },
    #[serde(rename = "prune_conversations")]
    PruneConversations {
        #[contract(starts_with = "proj_")]
        #[serde(rename = "projectId")]
        project_id: ::std::string::String,
        parameters: PruneProjectConversationsRequest,
    },
    #[serde(rename = "delete_project")]
    DeleteProject {
        #[contract(starts_with = "proj_")]
        #[serde(rename = "projectId")]
        project_id: ::std::string::String,
    },
}

string_enum!(MaintenanceOperationStatus {
    Queued = "queued",
    Running = "running",
    Cancelling = "cancelling",
    Succeeded = "succeeded",
    Failed = "failed",
    Cancelled = "cancelled",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct MaintenanceCurrentItem {
    #[serde(rename = "conversationId")]
    pub conversation_id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub title: ::std::option::Option<::std::string::String>,
    pub stage: ::std::string::String,
    #[contract(int, range(min = 0))]
    #[serde(rename = "removedRows")]
    pub removed_rows: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "detachedLinks")]
    pub detached_links: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum MaintenanceResult {
    #[serde(rename = "storage_cleanup")]
    StorageCleanup {
        targets: ::std::vec::Vec<StorageCleanupResultType>,
    },
    #[serde(rename = "prune_conversations")]
    PruneConversations {
        #[contract(int, range(min = 0))]
        #[serde(rename = "removedConversationCount")]
        removed_conversation_count: u64,
        #[contract(int, range(min = 0))]
        #[serde(rename = "removedLaunchCount")]
        removed_launch_count: u64,
    },
    #[serde(rename = "delete_project")]
    DeleteProject {
        #[serde(rename = "projectId")]
        project_id: ::std::string::String,
        #[contract(int, range(min = 0))]
        #[serde(rename = "removedConversationCount")]
        removed_conversation_count: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(check = "domains::maintenance_operation")]
pub struct MaintenanceOperation {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub revision: u64,
    pub kind: MaintenanceOperationKind,
    pub request: MaintenanceRequest,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub project: ::std::option::Option<Project>,
    pub status: MaintenanceOperationStatus,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(
        rename = "startedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub started_at: ::std::option::Option<::std::string::String>,
    #[contract(datetime)]
    #[serde(
        rename = "completedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub completed_at: ::std::option::Option<::std::string::String>,
    pub phase: ::std::string::String,
    pub message: ::std::string::String,
    pub cancellable: bool,
    #[serde(rename = "cancellationRequested")]
    pub cancellation_requested: bool,
    #[contract(int, range(min = 0))]
    #[serde(rename = "completedItems")]
    pub completed_items: u64,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "totalItems",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub total_items: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(rename = "completedTargets")]
    pub completed_targets: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "totalTargets")]
    pub total_targets: u64,
    #[serde(
        rename = "currentTarget",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub current_target: ::std::option::Option<StorageCleanupTarget>,
    #[serde(
        rename = "currentItem",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub current_item: ::std::option::Option<MaintenanceCurrentItem>,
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
    #[contract(int, range(min = 0))]
    #[serde(rename = "freedBytes")]
    pub freed_bytes: u64,
    pub warnings: ::std::vec::Vec<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub result: ::std::option::Option<MaintenanceResult>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StorageCleanupResult {
    #[contract(custom)]
    pub operation: MaintenanceOperation,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct MaintenanceGetParams(pub ::serde_json::Map<::std::string::String, ::serde_json::Value>);
newtype!(MaintenanceGetParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct MaintenanceGetResult {
    #[contract(custom)]
    pub operation: ::std::option::Option<MaintenanceOperation>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct MaintenanceCancelParams {
    #[serde(rename = "operationId")]
    pub operation_id: ::std::string::String,
}

pub type MaintenanceOperationResult = MaintenanceResult;

pub type MaintenanceCancelResult = StorageCleanupResult;
