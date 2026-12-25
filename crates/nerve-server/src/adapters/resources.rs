//! What agent settings are resolved against.

use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::ConfigError;
use nerve_config::agent::resources::{ResourceSource, ResourceValues};
use nerve_config::fence::Fence;
use nerve_config::ports::ModelChoice;
use nerve_contracts::{ModelSelection, ThinkingLevel};

use super::accounts::ProviderSettings;
use super::models::Catalogue;

pub struct AgentResources(pub Catalogue, pub Arc<ProviderSettings>);

#[async_trait]
impl ResourceSource for AgentResources {
    async fn prepare(&self, _project_id: &str) -> Result<(), ConfigError> {
        self.0.ready().await.map_err(ConfigError::msg)
    }

    fn capture(&self, _project_id: Option<&str>) -> (ResourceValues, Fence) {
        let models = self
            .0
            .listed(&self.1.document())
            .into_iter()
            .filter_map(|model| {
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
