//! Secrets of MCP entries in the credential vault: `mcp:user:<name>` for the user's
//! entries and `mcp:project:<projectId>:<name>` for a project's. An entry reads only its
//! own scope's secrets, and no agent surface returns a value.

use super::config::Scope;
use nerve_storage::secrets::{SecretError, SecretStore};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone)]
pub struct McpSecrets(pub Arc<SecretStore>);

/// The vault name; `None` for a project scope without a project.
fn key(scope: Scope, project_id: Option<&str>, name: &str) -> Option<String> {
    match scope {
        Scope::User => Some(format!("mcp:user:{name}")),
        Scope::Project => Some(format!("mcp:project:{}:{name}", project_id?)),
    }
}

impl McpSecrets {
    /// The values of the named secrets; a name with no value is left out.
    pub async fn values(
        &self,
        scope: Scope,
        project_id: Option<&str>,
        names: &[String],
    ) -> Result<BTreeMap<String, String>, SecretError> {
        let mut values = BTreeMap::new();
        for name in names {
            if let Some(key) = key(scope, project_id, name)
                && let Some(value) = self.0.get(&key).await?
            {
                values.insert(name.clone(), value);
            }
        }
        Ok(values)
    }

    /// Stores a value; `false` when a project scope names no project.
    pub async fn set(
        &self,
        scope: Scope,
        project_id: Option<&str>,
        name: &str,
        value: &str,
    ) -> Result<bool, SecretError> {
        let Some(key) = key(scope, project_id, name) else {
            return Ok(false);
        };
        self.0.set(&key, value).await?;
        Ok(true)
    }

    pub async fn delete(
        &self,
        scope: Scope,
        project_id: Option<&str>,
        names: &[String],
    ) -> Result<(), SecretError> {
        for name in names {
            if let Some(key) = key(scope, project_id, name) {
                self.0.delete(&key).await?;
            }
        }
        Ok(())
    }

    /// Deletes every secret of a removed project's entries.
    pub async fn delete_project(&self, project_id: &str) -> Result<(), SecretError> {
        let prefix = format!("mcp:project:{project_id}:");
        for name in self.0.list().await? {
            if name.starts_with(&prefix) {
                self.0.delete(&name).await?;
            }
        }
        Ok(())
    }
}
