#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchFolderCreateParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "expectedRevision")]
    pub expected_revision: ::std::string::String,
    #[contract(trim, len(min = 1))]
    pub label: ::std::string::String,
    #[contract(starts_with = "launchfolder_")]
    #[serde(rename = "parentFolderId", default)]
    pub parent_folder_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "beforeSibling", default)]
    pub before_sibling: ::std::option::Option<LaunchCatalogEntryRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchFolderCreateResult {
    pub folder: LaunchFolder,
    pub revision: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchFolderRenameParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "expectedRevision")]
    pub expected_revision: ::std::string::String,
    #[contract(starts_with = "launchfolder_")]
    #[serde(rename = "folderId")]
    pub folder_id: ::std::string::String,
    #[contract(trim, len(min = 1))]
    pub label: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchFolderRenameResult {
    pub folder: LaunchFolder,
    pub revision: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchFolderDeleteParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "expectedRevision")]
    pub expected_revision: ::std::string::String,
    #[contract(starts_with = "launchfolder_")]
    #[serde(rename = "folderId")]
    pub folder_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchFolderDeleteResult {
    pub ok: crate::lit::True,
    pub revision: ::std::string::String,
}
