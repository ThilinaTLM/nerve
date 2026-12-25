#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LaunchFolder {
    #[contract(starts_with = "launchfolder_")]
    pub id: ::std::string::String,
    #[contract(check = "domains::folder_label", len(min = 1))]
    pub label: ::std::string::String,
    #[contract(starts_with = "launchfolder_")]
    #[serde(rename = "parentFolderId")]
    pub parent_folder_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    pub order: u64,
}

string_enum!(LaunchDefinitionRunPolicy {
    Single = "single",
    Concurrent = "concurrent",
});

string_enum!(LaunchDefinitionScopeKind {
    Project = "project",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDefinitionScope {
    pub kind: LaunchDefinitionScopeKind,
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDefinition {
    #[contract(starts_with = "launchdef_")]
    pub id: ::std::string::String,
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
    #[serde(rename = "runPolicy", default = "crate::defaults::d46")]
    pub run_policy: LaunchDefinitionRunPolicy,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
    pub scope: LaunchDefinitionScope,
    #[contract(starts_with = "launchfolder_")]
    #[serde(rename = "parentFolderId")]
    pub parent_folder_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    pub order: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchDefinitionCatalog {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub revision: ::std::string::String,
    pub folders: ::std::vec::Vec<LaunchFolder>,
    pub definitions: ::std::vec::Vec<LaunchDefinition>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "kind")]
pub enum LaunchCatalogEntryRef {
    #[serde(rename = "folder")]
    Folder {
        #[contract(starts_with = "launchfolder_")]
        id: ::std::string::String,
    },
    #[serde(rename = "definition")]
    Definition {
        #[contract(starts_with = "launchdef_")]
        id: ::std::string::String,
    },
}

string_enum!(CreateLaunchDefinitionRequestRunPolicy {
    Single = "single",
    Concurrent = "concurrent",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct CreateLaunchDefinitionRequest {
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
    #[serde(rename = "runPolicy", default = "crate::defaults::d87")]
    pub run_policy: CreateLaunchDefinitionRequestRunPolicy,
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

string_enum!(PersistedLaunchDefinitionRunPolicy {
    Single = "single",
    Concurrent = "concurrent",
});

string_enum!(PersistedLaunchDefinitionScopeKind {
    Project = "project",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PersistedLaunchDefinitionScope {
    pub kind: PersistedLaunchDefinitionScopeKind,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PersistedLaunchDefinition {
    #[contract(starts_with = "launchdef_")]
    pub id: ::std::string::String,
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
    #[serde(rename = "runPolicy", default = "crate::defaults::d88")]
    pub run_policy: PersistedLaunchDefinitionRunPolicy,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
    pub scope: PersistedLaunchDefinitionScope,
    #[contract(starts_with = "launchfolder_")]
    #[serde(rename = "parentFolderId")]
    pub parent_folder_id: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 0))]
    pub order: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict, check = "domains::launch_definition_file")]
pub struct LaunchDefinitionFile {
    pub version: crate::lit::Int<2>,
    pub folders: ::std::vec::Vec<LaunchFolder>,
    pub definitions: ::std::vec::Vec<PersistedLaunchDefinition>,
}

string_enum!(LaunchDefinitionV1FileDefinitionsItemRunPolicy {
    Single = "single",
    Concurrent = "concurrent",
});

string_enum!(LaunchDefinitionV1FileDefinitionsItemScopeKind {
    Project = "project",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LaunchDefinitionV1FileDefinitionsItemScope {
    pub kind: LaunchDefinitionV1FileDefinitionsItemScopeKind,
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LaunchDefinitionV1FileDefinitionsItem {
    #[contract(starts_with = "launchdef_")]
    pub id: ::std::string::String,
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
    #[serde(rename = "runPolicy", default = "crate::defaults::d89")]
    pub run_policy: LaunchDefinitionV1FileDefinitionsItemRunPolicy,
    #[contract(datetime)]
    #[serde(rename = "createdAt")]
    pub created_at: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "updatedAt")]
    pub updated_at: ::std::string::String,
    #[contract(check = "domains::drop_project_id")]
    pub scope: LaunchDefinitionV1FileDefinitionsItemScope,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LaunchDefinitionV1File {
    pub version: crate::lit::Int<1>,
    pub definitions: ::std::vec::Vec<LaunchDefinitionV1FileDefinitionsItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct UpdateLaunchDefinitionRequest {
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
