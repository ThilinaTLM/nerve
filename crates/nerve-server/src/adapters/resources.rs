//! What agent settings are resolved against.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use async_trait::async_trait;
use nerve_config::ConfigError;
use nerve_config::agent::resources::{ResourceSource, ResourceValues};
use nerve_config::capture::SkillSources;
use nerve_config::fence::{Counter, Fence};
use nerve_config::ports::{ModelChoice, ProjectLookup};
use nerve_config::skills::discovery::{Catalogs, available_skills, skill_roots_in};
use nerve_contracts::{ModelSelection, ThinkingLevel};

use super::accounts::ProviderSettings;
use super::facts::Facts;
use super::models::Catalogue;

pub struct AgentResources(pub Catalogue, pub Arc<ProviderSettings>);

#[async_trait]
impl ResourceSource for AgentResources {
    async fn ready(&self) {}

    async fn prepare(&self, _project_id: &str) -> Result<(), ConfigError> {
        self.0.ready().await.map_err(ConfigError::msg)
    }

    fn capture(&self, _project_id: Option<&str>) -> (ResourceValues, Fence) {
        let models = self.0.listed(&self.1.document()).into_iter().map(|model| {
            let levels = model.supported_thinking_levels.iter();
            ModelChoice {
                selection: ModelSelection {
                    provider: model.provider,
                    model_id: model.model_id,
                },
                thinking_levels: levels
                    .filter_map(|level| {
                        serde_json::from_value::<ThinkingLevel>((*level).into()).ok()
                    })
                    .collect(),
            }
        });
        let values = ResourceValues {
            models: Arc::new(models.collect()),
            ..ResourceValues::default()
        };
        (values, Fence::new())
    }
}

/// Adds the skills that settings can switch: the project's and user's files, and the catalogs
/// that come with Nerve and the browser CLIs. A skill that is not listed here is never offered
/// to a model.
pub struct SkillResources {
    pub inner: Arc<dyn ResourceSource>,
    pub facts: Arc<Facts>,
    pub home: PathBuf,
    pub user_home: PathBuf,
    /// Set before the first turn; `ready` waits for the browser CLIs' skills.
    pub shipped: Arc<OnceLock<SkillSources>>,
    /// The file skill names of each prepared project.
    pub files: Mutex<HashMap<String, Vec<String>>>,
    pub changed: Counter,
}

#[async_trait]
impl ResourceSource for SkillResources {
    async fn ready(&self) {
        self.inner.ready().await;
        if let Some(shipped) = self.shipped.get() {
            shipped.ready().await;
        }
    }

    async fn prepare(&self, project_id: &str) -> Result<(), ConfigError> {
        self.inner.prepare(project_id).await?;
        let Some(project) = self.facts.project(project_id) else {
            return Ok(());
        };
        // Read on every call, so a skill added while the server runs is offered.
        let roots = skill_roots_in(
            Some(project.directory.as_ref()),
            &self.home,
            &self.user_home,
        );
        let names = tokio::task::spawn_blocking(move || {
            let catalogs = Catalogs {
                nerve: &[],
                agent_browser: &[],
                browser_valet: &[],
            };
            let found = available_skills(&roots, None, catalogs)?;
            let names = found.iter().filter_map(|skill| skill["name"].as_str());
            Ok::<_, ConfigError>(names.map(str::to_owned).collect::<Vec<_>>())
        })
        .await
        .map_err(|error| ConfigError::msg(error.to_string()))??;
        let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        if files.get(project_id) != Some(&names) {
            files.insert(project_id.to_owned(), names);
            self.changed.bump();
        }
        Ok(())
    }

    fn capture(&self, project_id: Option<&str>) -> (ResourceValues, Fence) {
        let (mut values, mut fence) = self.inner.capture(project_id);
        fence.watch(&self.changed);
        let files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        let file = project_id.and_then(|id| files.get(id)).cloned();
        let eligible = &mut values.eligible_skills;
        eligible.insert("file".into(), file.unwrap_or_default());
        if let Some(shipped) = self.shipped.get() {
            let names = |skills: &[nerve_config::skills::Skill]| {
                skills.iter().map(|skill| skill.name.clone()).collect()
            };
            eligible.insert("nerve".into(), names(&shipped.nerve));
            eligible.insert(
                "agentBrowser".into(),
                names(&shipped.agent_browser.skills()),
            );
            eligible.insert(
                "browserValet".into(),
                names(&shipped.browser_valet.skills()),
            );
        }
        (values, fence)
    }
}
