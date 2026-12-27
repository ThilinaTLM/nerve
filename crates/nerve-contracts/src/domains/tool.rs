#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct ToolListResult {
    pub tools: ::std::vec::Vec<ToolDescriptor>,
}

pub type ToolListParams = ModelListParams;
