#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct ProjectListParams(pub ::serde_json::Map<::std::string::String, ::serde_json::Value>);
newtype!(ProjectListParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(transparent)]
pub struct ProjectListResult(pub ::std::vec::Vec<Project>);
newtype!(ProjectListResult, ::std::vec::Vec<Project>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectCreateParams {
    pub id: ::std::string::String,
    pub name: ::std::string::String,
    pub directory: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectDeleteParams {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(transparent)]
pub struct ProjectDeleteResult(pub ());
newtype!(ProjectDeleteResult, ());

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectConfigurationHealthParams {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectConfigurationResolveParams {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(flatten)]
    pub resolution: crate::ResolveProjectConfiguration,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectGetParams {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(transparent)]
pub struct ProjectGetResult(pub ::std::option::Option<Project>);
newtype!(ProjectGetResult, ::std::option::Option<Project>);

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ProjectUpdateParamsPatch {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub directory: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectUpdateParams {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub patch: ProjectUpdateParamsPatch,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectOpenEditorParams {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    pub editor: ProjectEditor,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProjectOpenTerminalParams {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub path: ::std::option::Option<::std::string::String>,
}
