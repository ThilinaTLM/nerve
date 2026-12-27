//! `launches/definitions.json` of a project, over the project configuration service.

use std::sync::Arc;

use async_trait::async_trait;
use futures::future::FutureExt;
use nerve_config::ConfigError;
use nerve_config::project::{Mutation, Project, ProjectMigration, ProjectType, Unusable};
use nerve_contracts::LaunchDefinitionFile;
use serde_json::Value;

use super::definitions::{
    DEFINITIONS_LEGACY_PATH, DEFINITIONS_PATH, DEFINITIONS_VERSION, DefinitionFiles, FileChange,
    FileProblem, empty_file, migrate_v1,
};
use crate::ServiceError;
use crate::ports::Projects;

struct LaunchDefinitionsType;

fn unusable(error: impl std::fmt::Display) -> Unusable {
    Unusable(error.to_string())
}

impl ProjectType for LaunchDefinitionsType {
    fn id(&self) -> &str {
        "launch-definitions"
    }
    fn label(&self) -> &str {
        "Launch definitions"
    }
    fn reset_description(&self) -> &str {
        "All launch definitions in this project will be removed."
    }
    fn path(&self) -> &str {
        DEFINITIONS_PATH
    }
    fn current_version(&self) -> u64 {
        DEFINITIONS_VERSION
    }
    fn version(&self) -> (&str, u64) {
        ("version", 1)
    }
    fn migrate(&self, _version: u64, value: Value) -> Result<Value, Unusable> {
        migrate_v1(value).map_err(unusable)
    }
    fn validate(&self, value: &Value) -> Result<Value, Unusable> {
        nerve_contracts::normalize::<LaunchDefinitionFile>(value).map_err(|issues| {
            let Some(first) = issues.0.first() else {
                return unusable("Project configuration is invalid.");
            };
            let at: Vec<String> = first
                .path
                .iter()
                .map(|key| key.as_str().map_or_else(|| key.to_string(), str::to_owned))
                .collect();
            let prefix = match at.join(".") {
                at if at.is_empty() => at,
                at => format!("{at}: "),
            };
            let more = match issues.0.len() {
                1 => String::new(),
                count => format!(" (+{} more)", count - 1),
            };
            unusable(format!("{prefix}{}{more}", first.message))
        })
    }
    fn fallback(&self) -> Value {
        serde_json::to_value(empty_file()).unwrap_or_default()
    }
    fn reset(&self) -> Option<Value> {
        Some(self.fallback())
    }
    fn legacy_files(&self) -> Vec<String> {
        let legacy = DEFINITIONS_LEGACY_PATH;
        vec![legacy.to_owned()]
    }
}

/// The message the reference gives for a project folder that is gone.
fn missing(directory: &str, error: std::io::Error) -> ServiceError {
    if error.kind() != std::io::ErrorKind::NotFound {
        return error.into();
    }
    ServiceError::internal(format!(
        "ENOENT: no such file or directory, realpath '{directory}'"
    ))
}

pub struct ProjectDefinitionFiles {
    migrations: ProjectMigration,
    projects: Arc<dyn Projects>,
}

fn config_error(error: ConfigError) -> ServiceError {
    match error {
        ConfigError::Coded {
            status,
            code,
            message,
            retryable,
        } => {
            if code == "PROJECT_CONFIGURATION_BUSY" {
                return ServiceError::new(409, "LAUNCH_CATALOG_BUSY", message).retryable();
            }
            let error = ServiceError::new(status, code, message);
            if retryable { error.retryable() } else { error }
        }
        other => ServiceError::internal(other.to_string()),
    }
}

impl ProjectDefinitionFiles {
    pub fn new(migrations: ProjectMigration, projects: Arc<dyn Projects>) -> Self {
        migrations.register(Arc::new(LaunchDefinitionsType));
        Self {
            migrations,
            projects,
        }
    }

    async fn project(&self, project_id: &str) -> Result<Project, ServiceError> {
        let project = self
            .projects
            .get(project_id)
            .ok_or_else(|| ServiceError::new(404, "PROJECT_NOT_FOUND", "Project not found"))?;
        Ok(Project {
            id: project.id,
            directory: tokio::fs::canonicalize(&project.directory)
                .await
                .map(nerve_compat::path::plain)
                .map_err(|error| missing(&project.directory, error))?,
        })
    }

    async fn loaded(
        &self,
        project_id: &str,
    ) -> Result<nerve_config::project::Loaded, ServiceError> {
        let project = self.project(project_id).await?;
        Ok(self.migrations.load(&project, &LaunchDefinitionsType).await)
    }
}

#[async_trait]
impl DefinitionFiles for ProjectDefinitionFiles {
    async fn load(&self, project_id: &str) -> Result<LaunchDefinitionFile, ServiceError> {
        let loaded = self.loaded(project_id).await?;
        serde_json::from_value(loaded.value)
            .map_err(|error| ServiceError::internal(error.to_string()))
    }

    async fn transact(&self, project_id: &str, change: FileChange) -> Result<(), ServiceError> {
        let project = self.project(project_id).await?;
        let mutate = |current: Value| {
            async move {
                let outcome = (|| {
                    let mut file: LaunchDefinitionFile = serde_json::from_value(current)
                        .map_err(|error| ServiceError::internal(error.to_string()))?;
                    let write = change(&mut file)?;
                    let value = serde_json::to_value(&file)
                        .map_err(|error| ServiceError::internal(error.to_string()))?;
                    Ok::<_, ServiceError>(write.then_some(value))
                })();
                Ok(match outcome {
                    Ok(Some(value)) => (Ok(()), Mutation::Write(value)),
                    Ok(None) => (Ok(()), Mutation::Keep),
                    Err(error) => (Err(error), Mutation::Keep),
                })
            }
            .boxed()
        };
        self.migrations
            .transact(&project, &LaunchDefinitionsType, mutate, true)
            .await
            .map_err(config_error)?
    }

    async fn problem(&self, project_id: &str) -> Result<Option<FileProblem>, ServiceError> {
        self.loaded(project_id).await?;
        let health = self.migrations.health(project_id);
        let issue = health["issues"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|issue| {
                issue["type"] == LaunchDefinitionsType.id()
                    && (issue["classification"] == "corrupted"
                        || issue["classification"] == "incompatible")
            });
        Ok(issue.map(|issue| FileProblem {
            path: issue["path"].as_str().unwrap_or_default().to_owned(),
            reason: issue["message"].as_str().unwrap_or_default().to_owned(),
        }))
    }
}

#[cfg(test)]
#[path = "tests/config.rs"]
mod tests;
