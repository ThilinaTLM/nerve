#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct LaunchListParams(pub ::serde_json::Map<::std::string::String, ::serde_json::Value>);
newtype!(LaunchListParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct LaunchListResult {
    pub launches: ::std::vec::Vec<LaunchRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchGetParams {
    #[contract(starts_with = "launch_")]
    #[serde(rename = "launchId")]
    pub launch_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchGetResult {
    pub launch: LaunchRecord,
}

string_enum!(LaunchLogsParamsMode {
    Recent = "recent",
    Errors = "errors",
    Warnings = "warnings",
    SinceCursor = "since_cursor",
    FirstFailure = "first_failure",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(check = "domains::launch_log_query")]
pub struct LaunchLogsParams {
    #[contract(starts_with = "launch_")]
    #[serde(rename = "launchId")]
    pub launch_id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<LaunchLogsParamsMode>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "sinceSeq",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub since_seq: ::std::option::Option<u64>,
    #[contract(int, range(min = 0))]
    #[serde(
        rename = "beforeSeq",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub before_seq: ::std::option::Option<u64>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub contains: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub regex: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0, max = 20))]
    #[serde(
        rename = "contextLines",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub context_lines: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0, max = 500))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub limit: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchStartDefinitionParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(starts_with = "launchdef_")]
    #[serde(rename = "definitionId")]
    pub definition_id: ::std::string::String,
    #[contract(items(min = 1))]
    #[serde(
        rename = "terminateListeners",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub terminate_listeners: ::std::option::Option<::std::vec::Vec<LaunchPortConflictListener>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchCancelParams {
    #[contract(starts_with = "launch_")]
    #[serde(rename = "launchId")]
    pub launch_id: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub signal: ::std::option::Option<LaunchSignal>,
    #[contract(int, range(gt = 0, max = 30000))]
    #[serde(
        rename = "timeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub timeout_ms: ::std::option::Option<u64>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub reason: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchCancelResult {
    pub launch: LaunchRecord,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchRestartParams {
    #[contract(starts_with = "launch_")]
    #[serde(rename = "launchId")]
    pub launch_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchRestartResult {
    pub launch: LaunchRecord,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDeleteResult {
    pub removed: crate::lit::True,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct LaunchPruneResult {
    #[contract(each(starts_with = "launch_"))]
    pub removed: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchStartResult {
    pub launch: LaunchRecord,
}

pub type LaunchDeleteParams = LaunchGetParams;

pub type LaunchPruneParams = LaunchListParams;
