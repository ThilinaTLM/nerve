//! What agent settings are resolved against, and what a request's prompt and
//! tools are built from. Extensions and MCP servers (area 08) are not wired yet.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::ConfigError;
use nerve_config::agent::resources::{ResourceSource, ResourceValues};
use nerve_config::extensions::Definition;
use nerve_config::fence::Fence;
use nerve_config::ports::{
    ExecutorResources, ExecutorResourcesInput, ExtensionCatalog, ExtensionRef, ModelChoice,
    PortError, PortResult, RuntimeResources, TurnToolSet, TurnTools, TurnToolsInput,
};
use nerve_contracts::{ExtensionCatalogEntry, ModelSelection, ThinkingLevel};

use super::models::Catalogue;

pub struct AgentResources(pub Catalogue);

#[async_trait]
impl ResourceSource for AgentResources {
    async fn prepare(&self, _project_id: &str) -> Result<(), ConfigError> {
        self.0.ready().await.map_err(ConfigError::msg)
    }

    fn capture(&self, _project_id: Option<&str>) -> (ResourceValues, Fence) {
        let models = self.0.listed().into_iter().filter_map(|model| {
            let levels = model.supported_thinking_levels.iter();
            Some(ModelChoice {
                selection: ModelSelection {
                    provider: model.provider,
                    model_id: model.model_id,
                },
                thinking_levels: levels
                    .filter_map(|level| {
                        serde_json::from_value::<ThinkingLevel>((*level).into()).ok()
                    })
                    .collect(),
            })
        });
        let values = ResourceValues {
            models: Arc::new(models.collect()),
            ..ResourceValues::default()
        };
        (values, Fence::new())
    }
}

/// `quick_script` and extension tools come with area 08's wiring.
pub struct NoTurnTools;

#[async_trait]
impl TurnTools for NoTurnTools {
    async fn tools(&self, _input: TurnToolsInput<'_>) -> PortResult<TurnToolSet> {
        Ok(TurnToolSet {
            definitions: Vec::new(),
            unavailable: Vec::new(),
        })
    }
}

pub struct NoExtensions;

#[async_trait]
impl ExtensionCatalog for NoExtensions {
    fn definitions(&self, _project_dir: Option<&Path>) -> Vec<Definition> {
        Vec::new()
    }

    fn generation(&self) -> u64 {
        0
    }

    async fn entries(&self, _: Option<&Path>) -> PortResult<Vec<ExtensionCatalogEntry>> {
        Ok(Vec::new())
    }

    async fn grant_consent(&self, _: ExtensionRef<'_>, _: &str) -> PortResult<String> {
        Ok("not_found".to_owned())
    }

    async fn reload(&self, _id: Option<&str>) -> PortResult<()> {
        Err(PortError("Extensions are not available yet.".to_owned()))
    }
}

/// The tool host resolves the runtimes of a call itself.
pub struct NoRuntimes;

#[async_trait]
impl ExecutorResources for NoRuntimes {
    async fn resolve(&self, _: ExecutorResourcesInput<'_>) -> PortResult<RuntimeResources> {
        Ok(RuntimeResources::default())
    }
}
