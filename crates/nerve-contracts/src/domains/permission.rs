#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct PermissionConfigurationGetParams {
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct PermissionRuleSaveParams {
    pub scope: Layer,
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(rename = "ruleSetId")]
    pub rule_set_id: ::std::string::String,
    #[serde(
        rename = "previousRuleId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub previous_rule_id: ::std::option::Option<::std::string::String>,
    #[contract(custom)]
    pub rule: PermissionRule,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PermissionRuleDeleteParams {
    pub scope: Layer,
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(rename = "ruleSetId")]
    pub rule_set_id: ::std::string::String,
    #[serde(rename = "ruleId")]
    pub rule_id: ::std::string::String,
}
