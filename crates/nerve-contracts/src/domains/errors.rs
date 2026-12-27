#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApiErrorBodyError {
    pub code: ::std::string::String,
    pub message: ::std::string::String,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub details: ::std::option::Option<::serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApiErrorBody {
    pub error: ApiErrorBodyError,
}
