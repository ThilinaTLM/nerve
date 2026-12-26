#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct CreatePinnedCommandRequest {
    #[contract(len(min = 1))]
    pub command: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cwd: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "runPolicy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub run_policy: ::std::option::Option<LaunchDefinitionRunPolicy>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PinnedCommand {
    #[contract(starts_with = "pin_")]
    pub id: ::std::string::String,
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    pub command: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cwd: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "runPolicy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub run_policy: ::std::option::Option<LaunchDefinitionRunPolicy>,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct PinnedCommandsResponse {
    pub commands: ::std::vec::Vec<PinnedCommand>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct UpdatePinnedCommandRequest {
    #[contract(len(min = 1))]
    pub command: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cwd: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "runPolicy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub run_policy: ::std::option::Option<LaunchDefinitionRunPolicy>,
}
