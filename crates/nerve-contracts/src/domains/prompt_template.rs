//! `promptTemplate.*`: reusable prompt text that `/name` inserts in the composer.

#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(PromptTemplateSource {
    Builtin = "builtin",
    User = "user",
    Project = "project",
});

string_enum!(PromptTemplateState {
    Active = "active",
    NeedsReview = "needs_review",
    Declined = "declined",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptTemplate {
    /// The command without its slash.
    #[contract(len(min = 1, max = 64))]
    pub name: ::std::string::String,
    /// What the command inserts, with `{{cursor}}` and `{{clipboard}}` as written.
    #[contract(len(min = 1))]
    pub text: ::std::string::String,
    pub source: PromptTemplateSource,
    pub state: PromptTemplateState,
    /// Another template with this name is used instead.
    pub overridden: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct PromptTemplateListParams {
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
pub struct PromptTemplateListResult {
    /// The project's, the user's, then the built-in ones; each group by name.
    pub templates: ::std::vec::Vec<PromptTemplate>,
    pub diagnostics: ::std::vec::Vec<FileDiagnostic>,
}

/// Which template file an operation means. A built-in one has no file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptTemplateKey {
    pub scope: Layer,
    #[contract(len(min = 1, max = 64))]
    pub name: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptTemplateSaveParams {
    /// The open project; needed when either scope is `project`.
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    /// The template being edited: it is changed, renamed or moved.
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub original: ::std::option::Option<PromptTemplateKey>,
    pub scope: Layer,
    #[contract(
        len(min = 1, max = 64),
        regex = "^(?!-)(?!.*--)[a-z0-9]+(?:-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    pub name: ::std::string::String,
    #[contract(trim, len(min = 1, max = 100000))]
    pub text: ::std::string::String,
    /// Restores a deleted project template that was not approved, without approving it.
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub unreviewed: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptTemplateDeleteParams {
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    pub scope: Layer,
    #[contract(len(min = 1, max = 64))]
    pub name: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PromptTemplateChangeResult {
    pub ok: crate::lit::True,
}

pub type PromptTemplateSaveResult = PromptTemplateChangeResult;

pub type PromptTemplateDeleteResult = PromptTemplateChangeResult;

/// Templates were saved or deleted. Without a project, the user's.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct PromptTemplatesChangedNotice {
    #[contract(starts_with = "proj_")]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}
