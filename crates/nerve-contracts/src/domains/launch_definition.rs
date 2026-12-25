#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDefinitionListParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDefinitionListResult {
    pub catalog: LaunchDefinitionCatalog,
}

string_enum!(LaunchDefinitionCreateParamsRunPolicy {
    Single = "single",
    Concurrent = "concurrent",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDefinitionCreateParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "expectedRevision")]
    pub expected_revision: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[contract(check = "domains::launch_command")]
    pub command: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cwd: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 1, max = 65535))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub port: ::std::option::Option<u64>,
    #[serde(rename = "runPolicy", default = "crate::defaults::d47")]
    pub run_policy: LaunchDefinitionCreateParamsRunPolicy,
    #[contract(starts_with = "launch_")]
    #[serde(
        rename = "sourceLaunchId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub source_launch_id: ::std::option::Option<::std::string::String>,
    #[contract(starts_with = "launchfolder_")]
    #[serde(rename = "parentFolderId", default)]
    pub parent_folder_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "beforeSibling", default)]
    pub before_sibling: ::std::option::Option<LaunchCatalogEntryRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDefinitionCreateResult {
    pub definition: LaunchDefinition,
    pub revision: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDefinitionUpdateParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "expectedRevision")]
    pub expected_revision: ::std::string::String,
    #[contract(starts_with = "launchdef_")]
    #[serde(rename = "definitionId")]
    pub definition_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
    #[contract(check = "domains::launch_command")]
    pub command: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub cwd: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 1, max = 65535))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub port: ::std::option::Option<u64>,
    #[serde(rename = "runPolicy")]
    pub run_policy: LaunchDefinitionRunPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDefinitionUpdateResult {
    pub definition: LaunchDefinition,
    pub revision: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDefinitionDeleteParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "expectedRevision")]
    pub expected_revision: ::std::string::String,
    #[contract(starts_with = "launchdef_")]
    #[serde(rename = "definitionId")]
    pub definition_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDefinitionDeleteResult {
    pub ok: crate::lit::True,
    pub revision: ::std::string::String,
}
