#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct PermissionRuleSetListResult {
    #[contract(each(custom))]
    #[serde(rename = "ruleSets")]
    pub rule_sets: ::std::vec::Vec<PermissionRuleSet>,
}

pub type PermissionRuleSetListResultRuleSetsItem = PermissionRuleSet;

pub type PermissionRuleSetListParams = ModelListParams;
