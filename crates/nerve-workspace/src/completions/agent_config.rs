//! [`CompletionConfiguration`] over the agent configuration service.

use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::agent::documents::Target;
use nerve_config::agent::profiles::Lookup;
use nerve_config::agent::resources::Layers;
use nerve_config::agent::service::{AgentService, Effective};
use nerve_contracts::CompletionScope;
use serde_json::{Value, json};

use super::providers::{CompletionConfiguration, ProfileEntry, ScopeSettings};
use crate::ServiceError;

/// Whether the user trusts a project's capability file as it is now.
pub trait CapabilityTrust: Send + Sync {
    fn is_trusted(&self, project_id: &str, path: &std::path::Path, digest: &str) -> bool;
}

pub struct AgentServiceConfiguration {
    pub service: AgentService,
    pub trust: Arc<dyn CapabilityTrust>,
}

fn config_error(error: nerve_config::ConfigError) -> ServiceError {
    ServiceError::internal(error.to_string())
}

fn unavailable() -> ServiceError {
    ServiceError::internal("Agent configuration unavailable")
}

impl AgentServiceConfiguration {
    async fn target(&self, scope: &CompletionScope) -> Result<Target, ServiceError> {
        match &scope.conversation_id {
            Some(id) => self.service.target(id).await.map_err(config_error),
            None => Ok(Target::Project(scope.project_id.clone())),
        }
    }
}

#[async_trait]
impl CompletionConfiguration for AgentServiceConfiguration {
    async fn settings(&self, scope: &CompletionScope) -> Result<ScopeSettings, ServiceError> {
        let target = self.target(scope).await?;
        let health = self
            .service
            .ensure_loaded(&target)
            .await
            .map_err(config_error)?;
        let loaded = health.loaded().ok_or_else(unavailable)?;
        let (child, resolution) = match &scope.conversation_id {
            Some(id) => match self.service.effective(id).await.map_err(config_error)? {
                Effective::Available {
                    child, resolution, ..
                } => (child, resolution),
                Effective::Unavailable { .. } => return Err(unavailable()),
            },
            None => {
                let defaults = self
                    .service
                    .capture_defaults(&scope.project_id)
                    .await
                    .map_err(config_error)?;
                let resolution = defaults
                    .snapshot
                    .resolve(Layers {
                        user: Some(&defaults.user),
                        project: Some(&defaults.project),
                        ..Layers::default()
                    })
                    .map_err(config_error)?;
                (false, resolution)
            }
        };
        let writable = !child
            && (scope.conversation_id.is_some()
                || health.status() == "missing-optional"
                || self
                    .trust
                    .is_trusted(&scope.project_id, &loaded.path, &loaded.digest));
        Ok(ScopeSettings {
            missing: resolution
                .diagnostics
                .iter()
                .filter(|issue| issue.code == "missing-reference")
                .map(|issue| issue.pointer.clone())
                .collect(),
            required: resolution
                .provenance
                .iter()
                .filter(|(_, value)| value.source == "requirement")
                .map(|(path, _)| path.clone())
                .collect(),
            settings: resolution.settings,
            writable,
            digest: loaded.digest.clone(),
            revision: loaded.revision,
        })
    }

    async fn save(
        &self,
        scope: &CompletionScope,
        base: &ScopeSettings,
        changes: Value,
    ) -> Result<(), ServiceError> {
        if !base.writable {
            return Err(ServiceError::internal(
                "Preference editing is unavailable for this scope",
            ));
        }
        let target = self.target(scope).await?;
        self.service
            .save(
                &target,
                &json!({
                    "expectedRevision": base.revision,
                    "expectedDigest": base.digest,
                    "changes": changes,
                    "resets": [],
                }),
            )
            .await
            .map_err(config_error)?;
        Ok(())
    }

    async fn child_profiles(&self, project_id: &str) -> Result<Vec<ProfileEntry>, ServiceError> {
        let listing = self
            .service
            .profiles()
            .list(Some(project_id), true)
            .await
            .map_err(config_error)?;
        Ok(listing
            .profiles
            .into_iter()
            .map(|(name, lookup)| {
                let (definition, revision) = match lookup {
                    Lookup::Available {
                        source,
                        digest,
                        definition,
                    } => (Some(definition), json!([source, digest])),
                    Lookup::Unavailable { diagnostics } => (None, json!(diagnostics)),
                };
                ProfileEntry {
                    name,
                    definition,
                    revision,
                }
            })
            .collect())
    }
}
