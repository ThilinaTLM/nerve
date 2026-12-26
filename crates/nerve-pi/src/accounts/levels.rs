//! Which definition an account uses and who sees it. Port of
//! `domains/accounts/account-levels.ts`. A `project_id` of `None` is the user level.

use super::provider::CredentialCode;
use super::repository::AccountRow;
use serde_json::Value;
use std::sync::Arc;

/// An account kind as a composition defines it. Kinds of built-in and user extensions are
/// available everywhere; a kind a project's own extension defines belongs to that project.
#[derive(Debug, Clone)]
pub struct AccountDefinition {
    pub kind: Arc<Value>,
    pub project_id: Option<String>,
    pub credentials: Option<Arc<CredentialCode>>,
}

impl AccountDefinition {
    pub fn name(&self) -> &str {
        self.kind["kind"].as_str().unwrap_or_default()
    }

    pub fn label(&self) -> &str {
        self.kind["label"].as_str().unwrap_or_default()
    }

    /// Whether an account of this definition may live at `project_id`.
    pub fn allows_level(&self, project_id: Option<&str>) -> bool {
        self.project_id.is_none() || self.project_id.as_deref() == project_id
    }
}

pub fn level_of(project_id: Option<&str>) -> &'static str {
    match project_id {
        None => "user",
        Some(_) => "project",
    }
}

/// The definition an account row uses; `None` when its extension is gone or off.
pub fn definition_of<'a>(
    definitions: &'a [AccountDefinition],
    row: &AccountRow,
) -> Option<&'a AccountDefinition> {
    definitions.iter().find(|definition| {
        definition.name() == row.kind && definition.allows_level(row.project_id.as_deref())
    })
}

/// Whether an account is offered to a scope: a project sees user-level accounts and its own;
/// a scope without a project sees user-level ones. An `account` setting saved at user scope
/// selects user-level accounts only (`user_level_only`).
pub fn visible_to(row: &AccountRow, project_id: Option<&str>, user_level_only: bool) -> bool {
    match row.project_id.as_deref() {
        None => true,
        own => !user_level_only && own == project_id,
    }
}
