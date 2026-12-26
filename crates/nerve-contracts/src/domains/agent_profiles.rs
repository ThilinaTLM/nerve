#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct AgentProfilesChangedEvent {
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}
