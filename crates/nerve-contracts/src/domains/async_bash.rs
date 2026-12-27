#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AsyncBashCancelParams {
    #[serde(rename = "bashId")]
    pub bash_id: ::std::string::String,
}

pub type AsyncBashCancelResult = ProjectDeleteResult;
