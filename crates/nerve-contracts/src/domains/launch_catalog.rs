#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchCatalogMoveParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "expectedRevision")]
    pub expected_revision: ::std::string::String,
    pub entry: LaunchCatalogEntryRef,
    #[contract(starts_with = "launchfolder_")]
    #[serde(rename = "destinationFolderId")]
    pub destination_folder_id: ::std::option::Option<::std::string::String>,
    #[serde(rename = "beforeSibling")]
    pub before_sibling: ::std::option::Option<LaunchCatalogEntryRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LaunchCatalogMoveResult {
    pub revision: ::std::string::String,
}
