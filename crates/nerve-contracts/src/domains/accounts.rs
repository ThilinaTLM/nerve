#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct AccountsListParams {
    #[contract(len(min = 1))]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct AccountsListResult {
    pub accounts: ::std::vec::Vec<AccountView>,
    #[contract(each(custom))]
    pub kinds: ::std::vec::Vec<AccountKind>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AccountsSaveResult {
    pub account: AccountView,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccountsDeleteResult {
    pub deleted: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AccountsSignInResult {
    pub flow: OAuthFlowInfo,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccountsTestResult {
    pub health: AccountHealth,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct AccountsHealthListResult {
    pub health: ::std::vec::Vec<AccountHealth>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AccountsMoveResult {
    pub account: AccountView,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AccountsDuplicateResult {
    pub account: AccountView,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AccountsClearCredentialsResult {
    pub account: AccountView,
}

pub type AccountsHealthListParams = AuthProvidersListParams;
