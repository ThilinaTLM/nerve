//! The permission policy: rule sets and overlays composed into one policy, tool calls
//! normalized into requests, and the decision for a request.
//!
//! Globs run in QuickJS, so a check has two steps. [`prepare`] may block and answers every
//! glob question a request can ask; [`evaluate`] only looks the answers up and may run
//! inside a database job.

mod compose;
mod evaluate;
mod operation;
mod request;
pub mod shell;
mod suggest;

pub use compose::{
    ComposeInput, EffectivePolicy, EffectiveRule, built_in_rule_set, built_in_rule_sets, compose,
};
pub use evaluate::{Prepared, Stale, evaluate, prepare};
pub use operation::{
    OperationRisk, ScriptAdmission, ScriptCall, compose_script_admission, is_operation_rule,
    operation_request, suggest_operation_rules,
};
pub use request::{
    NormalizeInput, Operation, PermissionRequest, PermissionRoots, normalize_request,
};

use crate::catalog::CatalogError;
use crate::compat_js::JsError;

#[derive(Debug, thiserror::Error)]
pub enum PolicyError {
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Js(#[from] JsError),
    /// The arguments do not fit the tool's schema, or name no target.
    #[error("{0}")]
    Request(String),
    #[error("Permission policy is not total for this request.")]
    NotTotal,
    #[error("Permission policy data is invalid: {0}")]
    Data(#[from] serde_json::Error),
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
