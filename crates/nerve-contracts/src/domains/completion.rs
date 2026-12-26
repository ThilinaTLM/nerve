#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct CompletionSlashListResult {
    pub items: ::std::vec::Vec<CompletionItem>,
}

pub type CompletionSlashListResultItemsItem = CompletionItem;

pub type CompletionSlashListParams = ModelListParams;
