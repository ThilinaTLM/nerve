//! What agent settings are resolved against: skills, MCP servers, models, project
//! capabilities and sub-agent definitions.

use async_trait::async_trait;
use indexmap::IndexMap;
use nerve_contracts::{ModelSelection, ThinkingLevel};
use serde_json::{Value, json};

use super::resolve::{
    ProfileLayers, ResolveError, ResolveOptions, Resolved, freeze_child_preferences, resolve,
};
use super::settings::{entries, lead_settings, put};
use crate::error::{ConfigError, Result};
use crate::fence::Fence;
use crate::ports::ModelChoice;

#[derive(Debug, Clone, Default)]
pub struct ResourceValues {
    /// Per skill source.
    pub eligible_skills: IndexMap<String, Vec<String>>,
    pub eligible_mcp_servers: Vec<String>,
    pub models: std::sync::Arc<Vec<ModelChoice>>,
}

#[async_trait]
pub trait ResourceSource: Send + Sync {
    /// Refreshes what has to be read from disk or servers for a project.
    async fn prepare(&self, project_id: &str) -> Result<()>;
    /// Waits for what loads once while the server is already in use. Always awaited before
    /// `capture`, which would otherwise miss it.
    async fn ready(&self);
    /// The current values and what must stay unchanged for them. Memory only.
    fn capture(&self, project_id: Option<&str>) -> (ResourceValues, Fence);
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    /// The trusted overrides of the project capability file.
    pub capabilities: Value,
    pub capability_diagnostics: Vec<Value>,
    pub values: ResourceValues,
    /// Enabled defaults of the sub-agent definitions; `None` for a child.
    pub subagent_defaults: Option<IndexMap<String, bool>>,
    pub fence: Fence,
}

/// The layers of one resolution.
#[derive(Debug, Clone, Copy, Default)]
pub struct Layers<'a> {
    pub child: bool,
    pub user: Option<&'a Value>,
    pub project: Option<&'a Value>,
    pub conversation: Option<&'a Value>,
    pub applied_profile: Option<&'a Value>,
    pub frozen_defaults: Option<&'a Value>,
    /// The choices a parent launches a child with.
    pub launch: Option<&'a Value>,
}

/// `appliedProfile` as the resolver takes it.
pub fn profile_layers(applied: &Value) -> ProfileLayers {
    ProfileLayers {
        name: applied["name"].as_str().unwrap_or_default().to_owned(),
        recommendations: applied["recommendations"].clone(),
        requirements: applied["requirements"].clone(),
    }
}

const LEVELS: [ThinkingLevel; 7] = [
    ThinkingLevel::Off,
    ThinkingLevel::Minimal,
    ThinkingLevel::Low,
    ThinkingLevel::Medium,
    ThinkingLevel::High,
    ThinkingLevel::Xhigh,
    ThinkingLevel::Max,
];

impl Snapshot {
    fn model(&self, selection: &ModelSelection) -> Option<&ModelChoice> {
        self.values.models.iter().find(|choice| {
            choice.selection.provider == selection.provider
                && choice.selection.model_id == selection.model_id
        })
    }

    /// The nearest supported level, upwards first. A model that is not in the catalog
    /// supports none.
    fn clamp(&self, selection: &ModelSelection, level: ThinkingLevel) -> ThinkingLevel {
        let Some(model) = self.model(selection) else {
            return ThinkingLevel::Off;
        };
        let supported = &model.thinking_levels;
        if supported.contains(&level) {
            return level;
        }
        let at = LEVELS.iter().position(|l| *l == level).unwrap_or(0);
        LEVELS[at..]
            .iter()
            .chain(LEVELS[..at].iter().rev())
            .find(|l| supported.contains(l))
            .or(supported.first())
            .copied()
            .unwrap_or(ThinkingLevel::Off)
    }

    /// Calls `use_options` with the resolver options of `layers`.
    fn with_options<T>(
        &self,
        layers: Layers<'_>,
        use_options: impl FnOnce(ResolveOptions<'_>) -> std::result::Result<T, ResolveError>,
    ) -> Result<T> {
        let applied = layers
            .applied_profile
            .filter(|value| value.is_object())
            .map(profile_layers);
        let clamp = |selection: &ModelSelection, level| self.clamp(selection, level);
        let available = |pointer: &str, value: &Value| {
            !pointer.ends_with("/model")
                || self.values.models.iter().any(|choice| {
                    value["provider"] == choice.selection.provider.as_str()
                        && value["modelId"] == choice.selection.model_id.as_str()
                })
        };
        use_options(ResolveOptions {
            child: layers.child,
            subagent_defaults: self.subagent_defaults.as_ref(),
            user: layers.user,
            project: layers.project,
            process: None,
            conversation: layers.conversation,
            applied_profile: applied.as_ref(),
            frozen_defaults: layers.frozen_defaults,
            launch: layers.launch,
            eligible_skills: Some(&self.values.eligible_skills),
            eligible_mcp_servers: Some(&self.values.eligible_mcp_servers),
            clamp_thinking: Some(&clamp),
            reference_available: Some(&available),
        })
        .map_err(|error| ConfigError::msg(error.to_string()))
    }

    pub fn resolve(&self, layers: Layers<'_>) -> Result<Resolved> {
        self.with_options(layers, |options| resolve(&options))
    }

    /// The preferences a new child keeps for its whole life.
    pub fn freeze_child(&self, layers: Layers<'_>) -> Result<Value> {
        self.with_options(layers, |options| freeze_child_preferences(&options))
    }

    /// Resolution below a conversation: recommendations, never requirements or choices.
    pub fn inherited(&self, layers: Layers<'_>) -> Result<Value> {
        self.with_options(layers, super::normalize::inherited_conversation_settings)
    }

    /// Project capabilities below the project's own overrides, by canonical merge units.
    pub fn project_settings(&self, overrides: Option<&Value>) -> Result<Value> {
        let mut result = json!({});
        for source in [Some(&self.capabilities), overrides].into_iter().flatten() {
            for (pointer, value) in entries(source) {
                if !pointer.is_empty() {
                    put(&mut result, &pointer, value);
                }
            }
        }
        Ok(lead_settings(&result)?)
    }
}
