#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ActivityScope {
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "projectName",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_name: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "repositoryPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub repository_path: ::std::option::Option<::std::string::String>,
}

string_enum!(ActivityStatus {
    Queued = "queued",
    Running = "running",
    Succeeded = "succeeded",
    Failed = "failed",
    Cancelled = "cancelled",
    Interrupted = "interrupted",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct UnreadableConversation {
    pub id: ::std::string::String,
    pub title: ::std::string::String,
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "projectName")]
    pub project_name: ::std::string::String,
    pub error: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ActivityProgress {
    #[contract(range(min = 0))]
    #[serde(serialize_with = "crate::num::f64")]
    pub completed: f64,
    #[contract(range(gt = 0))]
    #[serde(serialize_with = "crate::num::f64")]
    pub total: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ActivityError {
    pub message: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub category: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ActivityActions {
    pub cancel: bool,
    pub retry: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct Activity {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[serde(
        rename = "parentId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub parent_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    pub revision: u64,
    #[contract(len(min = 1))]
    pub kind: ::std::string::String,
    pub title: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub scope: ::std::option::Option<ActivityScope>,
    pub status: ActivityStatus,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub phase: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub notice: ::std::option::Option<bool>,
    #[serde(
        rename = "unreadableConversations",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub unreadable_conversations: ::std::option::Option<::std::vec::Vec<UnreadableConversation>>,
    #[contract(len(min = 1))]
    #[serde(
        rename = "settingsPage",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub settings_page: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub progress: ::std::option::Option<ActivityProgress>,
    #[contract(datetime)]
    #[serde(rename = "startedAt")]
    pub started_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(
        rename = "finishedAt",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub finished_at: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<ActivityError>,
    pub actions: ActivityActions,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct ActivityListParams(pub ::serde_json::Map<::std::string::String, ::serde_json::Value>);
newtype!(ActivityListParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct ActivityListResult {
    pub activities: ::std::vec::Vec<Activity>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ActivityCancelParams {
    #[contract(len(min = 1))]
    #[serde(rename = "activityId")]
    pub activity_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ActivityCancelResult {
    pub accepted: bool,
    #[serde(
        rename = "activityId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub activity_id: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ActivityDismissResult {
    #[contract(int, range(min = 0))]
    pub removed: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ActivityDeleteConversationParams {
    #[contract(items(min = 1), each(len(min = 1)))]
    #[serde(rename = "conversationIds")]
    pub conversation_ids: ::std::vec::Vec<::std::string::String>,
}

pub type ActivityUnreadableConversationsItem = UnreadableConversation;

pub type ActivityRetryParams = ActivityCancelParams;

pub type ActivityRetryResult = ActivityCancelResult;

pub type ActivityDismissParams = ActivityCancelParams;

pub type ActivityClearParams = ActivityListParams;

pub type ActivityClearResult = ActivityDismissResult;

pub type ActivityDeleteConversationResult = ActivityDismissResult;
