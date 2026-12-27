#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ScratchNoteListParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ScratchNoteListResult {
    pub notes: ::std::vec::Vec<ScratchNotesScratchNote>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ScratchNoteCreateParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(trim, len(min = 1, max = 200))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub title: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 100000))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub content: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ScratchNoteCreateResult {
    pub note: ScratchNotesScratchNote,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(check = "domains::scratch_note_update")]
pub struct ScratchNoteUpdateParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(starts_with = "note_")]
    #[serde(rename = "noteId")]
    pub note_id: ::std::string::String,
    #[contract(trim, len(min = 1, max = 200))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub title: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 100000))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub content: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ScratchNoteUpdateResult {
    pub note: ScratchNotesScratchNote,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ScratchNoteDeleteParams {
    #[contract(starts_with = "proj_")]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(starts_with = "note_")]
    #[serde(rename = "noteId")]
    pub note_id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ScratchNoteDeleteResult {
    pub ok: crate::lit::True,
}
