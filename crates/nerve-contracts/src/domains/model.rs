#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct ModelListParams(pub ::serde_json::Map<::std::string::String, ::serde_json::Value>);
newtype!(ModelListParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ModelListResult {
    pub models: ::std::vec::Vec<ModelInfo>,
}
