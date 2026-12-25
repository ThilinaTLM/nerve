//! The scoped configuration operations clients call, in their wire shapes. Port of
//! `scoped-configuration-operations.ts`.

use serde_json::{Value, json};

use super::documents::{Target, diagnostic, health_diagnostics};
use super::service::{AgentService, Layer};
use super::views::document_source;
use crate::error::{ConfigError, Result};
use crate::store::{Health, Saved};

impl AgentService {
    fn diagnostics_of(&self, target: &Target) -> Vec<Value> {
        let scope = target.name();
        self.health()
            .into_iter()
            .filter(|issue| {
                issue["scope"] == scope
                    && match target {
                        Target::User => true,
                        Target::Project(id) | Target::Conversation { id, .. } => {
                            issue["scopeId"] == id.as_str()
                        }
                    }
            })
            .collect()
    }

    fn mutation_failure(&self, target: &Target, error: &ConfigError) -> Result<Value> {
        let diagnostics = self.diagnostics_of(target);
        if matches!(error, ConfigError::Conflict) {
            return Ok(json!({"status": "conflict", "diagnostics": diagnostics}));
        }
        if !diagnostics.is_empty() {
            return Ok(json!({"status": "unavailable", "diagnostics": diagnostics}));
        }
        let path = self.document_path(target)?;
        let mut invalid = diagnostic(target, "agent", &path, "invalid-mutation", "", None);
        invalid["affectedCapability"] = "agent-configuration".into();
        invalid["recoveryChoices"] = json!(["retry", "reload", "repair"]);
        Ok(json!({"status": "invalid", "diagnostics": [invalid]}))
    }

    /// The answer when what a document inherits from cannot be read.
    fn unavailable_dependencies(&self, target: &Target, document: &str, path: &str) -> Value {
        let (project, inherits) = match target {
            Target::User => (None, true),
            Target::Project(id) => (Some(id.as_str()), true),
            Target::Conversation {
                project_id, child, ..
            } => (Some(project_id.as_str()), !*child),
        };
        let mut diagnostics: Vec<Value> = self
            .health()
            .into_iter()
            .filter(|issue| {
                issue["document"] == document
                    && ((issue["scope"] == "user" && inherits)
                        || (issue["scope"] == "project"
                            && inherits
                            && project.is_some_and(|id| issue["scopeId"] == id))
                        || matches!(target, Target::Conversation { id, .. }
                            if issue["scope"] == "conversation" && issue["scopeId"] == id.as_str()))
            })
            .collect();
        if diagnostics.is_empty() {
            let mut changing =
                diagnostic(target, document, path, "dependencies-changing", "", None);
            changing["recoveryChoices"] = json!(["retry"]);
            diagnostics.push(changing);
        }
        json!({"status": "unavailable", "diagnostics": diagnostics})
    }

    /// `GetAgentConfigurationResult`.
    pub async fn get_scope(&self, target: &Target) -> Result<Value> {
        let state = self.ensure_loaded(target).await?;
        let Some(loaded) = state.loaded() else {
            return Ok(unavailable(target, "agent", &state));
        };
        let layer = Layer::of(target, loaded);
        let Ok(inherited) = self.inherited_settings(target).await else {
            return Ok(self.unavailable_dependencies(target, "agent", &layer.path));
        };
        let mut result = json!({
            "status": "available",
            "source": document_source(&layer),
            "overrides": layer.document["overrides"],
            "inherited": inherited,
        });
        if matches!(target, Target::Project(_)) {
            let trust = self.trust_state(target, &layer.path, Some(&layer.digest));
            result["trustState"] = json!(trust);
        }
        Ok(result)
    }

    fn saved(&self, target: &Target, saved: &Saved) -> Value {
        let layer = Layer::of(target, &saved.value);
        json!({
            "status": "saved",
            "source": document_source(&layer),
            "overrides": layer.document["overrides"],
        })
    }

    /// `SaveAgentConfigurationResult`; `mutation` is the request without its scope.
    pub async fn save_scope(&self, target: &Target, mutation: &Value) -> Result<Value> {
        match self.save(target, mutation).await {
            Ok(saved) => Ok(self.saved(target, &saved)),
            Err(error) => self.mutation_failure(target, &error),
        }
    }

    /// `GetCreationPreferencesResult` of the user or a project.
    pub async fn get_creation(&self, target: &Target) -> Result<Value> {
        let state = self.load_creation(target).await?;
        let Some(loaded) = state.loaded() else {
            return Ok(unavailable(target, "conversation-defaults", &state));
        };
        let layer = Layer::of(target, loaded);
        let project = match target {
            Target::Project(id) => Some(id.as_str()),
            _ => None,
        };
        let read = async {
            let preferences = self.creation_preferences(project).await?;
            if preferences["status"] == "unavailable" {
                return Ok(preferences);
            }
            Ok::<_, ConfigError>(json!({
                "status": "available",
                "source": document_source(&layer),
                "overrides": layer.document["overrides"],
                "effective": preferences["overrides"],
                "inherited": self.inherited_creation_preferences(target).await?,
                "diagnostics": preferences["diagnostics"],
            }))
        };
        Ok(read.await.unwrap_or_else(|_| {
            self.unavailable_dependencies(target, "conversation-defaults", &layer.path)
        }))
    }

    /// `SaveCreationPreferencesResult`.
    pub async fn save_creation_scope(&self, target: &Target, mutation: &Value) -> Result<Value> {
        match self.save_creation(target, mutation).await {
            Ok(saved) => Ok(self.saved(target, &saved)),
            Err(error) => self.mutation_failure(target, &error),
        }
    }
}

fn unavailable(target: &Target, document: &str, state: &Health) -> Value {
    json!({
        "status": "unavailable",
        "diagnostics": health_diagnostics(target, document, state),
    })
}

#[cfg(test)]
#[path = "tests/operations.rs"]
mod tests;
