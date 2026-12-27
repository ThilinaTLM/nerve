//! What can be configured, its state and its problems, for the `configuration.*` tool and
//! the Settings pages. A new kind of thing becomes visible by registering a provider; the
//! registry knows no kind. Port of `resource-registry.ts`.

mod agent;
mod findings;
mod permissions;
mod port;
mod reload;
mod skills;

use std::path::PathBuf;

use async_trait::async_trait;
use serde_json::{Value, json};

pub use agent::{AgentResources, explain};
pub use findings::{Approval, Finding, needs_attention, resources_from_findings};
pub use permissions::PermissionResources;
pub use port::{ConfigurationTools, Models, ViewContext};
pub use reload::{reload_blocked, reload_target};
pub use skills::SkillResources;

use crate::error::{ConfigError, Result};

/// Whose resources are asked for: the user's, or those of one project.
#[derive(Debug, Clone, Default)]
pub struct ResourceContext {
    /// The project scope; else the user scope.
    pub project_scope: bool,
    /// The open project; absent at user scope with no project open.
    pub project_id: Option<String>,
    pub project_directory: Option<PathBuf>,
    pub conversation_id: Option<String>,
}

impl ResourceContext {
    pub fn scope(&self) -> &'static str {
        if self.project_scope {
            "project"
        } else {
            "user"
        }
    }

    /// The project a project-scope request names.
    pub fn project(&self) -> Result<&str> {
        self.project_id
            .as_deref()
            .ok_or_else(|| ConfigError::msg("No project is open."))
    }
}

/// The owner of one or more kinds of configurable thing. Resources are
/// `ConfigurationResource`s.
#[async_trait]
pub trait ResourceProvider: Send + Sync {
    /// The kind a failure of this provider is reported under.
    fn kind(&self) -> &'static str;
    /// What is in effect now, from loaded state. Built-ins come with the user scope.
    async fn list(&self, context: &ResourceContext) -> Result<Vec<Value>>;
    /// Validates the files on disk, changes nothing, returns what has a diagnostic.
    async fn check(&self, context: &ResourceContext) -> Result<Vec<Value>>;
    /// Activates what is valid, keeps the loaded version of what is not.
    async fn reload(&self, context: &ResourceContext) -> Result<Vec<Value>>;
}

#[derive(Debug, Clone, Copy)]
enum Operation {
    List,
    Check,
    Reload,
}

#[derive(Default)]
pub struct ResourceRegistry {
    providers: Vec<Box<dyn ResourceProvider>>,
}

impl ResourceRegistry {
    /// Reload runs in registration order: register what others refer to first (rule sets
    /// before preferences).
    pub fn register(&mut self, provider: Box<dyn ResourceProvider>) {
        self.providers.push(provider);
    }

    pub async fn list(&self, context: &ResourceContext) -> Vec<Value> {
        self.each(context, Operation::List).await
    }

    pub async fn check(&self, context: &ResourceContext) -> Vec<Value> {
        self.each(context, Operation::Check).await
    }

    pub async fn reload(&self, context: &ResourceContext) -> Vec<Value> {
        self.each(context, Operation::Reload).await
    }

    /// One provider's failure is its own resource; the others still answer.
    async fn each(&self, context: &ResourceContext, operation: Operation) -> Vec<Value> {
        let mut found = Vec::new();
        if context.project_scope && context.project_id.is_none() {
            return found;
        }
        for provider in &self.providers {
            let result = match operation {
                Operation::List => provider.list(context).await,
                Operation::Check => provider.check(context).await,
                Operation::Reload => provider.reload(context).await,
            };
            match result {
                Ok(resources) => found.extend(resources),
                Err(error) => found.push(json!({
                    "kind": provider.kind(),
                    "id": "(unavailable)",
                    "scope": "user",
                    "state": "invalid",
                    "diagnostics": [{
                        "level": "error",
                        "code": "provider-failed",
                        "message": format!("Could not be read: {error}"),
                    }],
                })),
            }
        }
        found
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
