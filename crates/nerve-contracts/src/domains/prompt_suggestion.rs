#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptSuggestionListForProjectParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(starts_with = "conv_")]
    #[serde(
        rename = "conversationId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_id: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct PromptSuggestionStatusesListParams {
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct PromptSuggestionStatusesListResult {
    pub statuses: ::std::vec::Vec<PromptSuggestionStatus>,
    #[serde(
        rename = "projectFile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_file: ::std::option::Option<PromptSuggestionProjectFile>,
}

string_enum!(PromptSuggestionProjectFileTrustResultStatus {
    Saved = "saved",
    Conflict = "conflict",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptSuggestionProjectFileTrustResult {
    pub status: PromptSuggestionProjectFileTrustResultStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptSuggestionEnabledUpdateResult {
    pub ok: crate::lit::True,
}
