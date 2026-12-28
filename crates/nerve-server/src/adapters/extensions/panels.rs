//! The panels of personal extensions, joined to the projects, settings, models and clients.

use std::path::PathBuf;
use std::sync::{Arc, Weak};

use async_trait::async_trait;
use nerve_config::extensions::{Context, UpTo};
use nerve_config::ports::ProjectLookup;
use nerve_extensions::host::ExtensionModels;
use nerve_extensions::personal::{PanelPorts, PanelScope};
use nerve_protocol::ports::NoticeSink;
use serde_json::json;

use super::models::ProjectModels;
use super::{Host, state_of};
use crate::ws::hub::Hub;

pub struct Ports {
    pub host: Arc<Host>,
    pub hub: Weak<Hub>,
}

#[async_trait]
impl PanelPorts for Ports {
    async fn scope(&self, project_id: &str) -> Result<PanelScope, String> {
        let project = self.host.facts.project(project_id);
        let project = project.ok_or("Project not found")?;
        let directory = PathBuf::from(project.directory);
        // The settings know the installed extensions once they are composed.
        let composed = self.host.catalog.compose(Some(&directory)).await;
        let context = Context {
            child: false,
            project_id: Some(project_id.to_owned()),
            conversation_id: None,
            applied_profile: None,
        };
        let resolution = self.host.settings.resolve(&context, UpTo::Project).await;
        let resolution = resolution.map_err(|error| error.to_string())?.to_json();
        let enabled = composed
            .personal
            .keys()
            .filter(|id| state_of(&resolution, id).is_some_and(|state| state.enabled))
            .cloned()
            .collect();
        let models = self.host.models.get().map(|sources| {
            Arc::new(ProjectModels {
                sources: sources.clone(),
                project_id: project_id.to_owned(),
            }) as Arc<dyn ExtensionModels>
        });
        Ok(PanelScope {
            directory,
            enabled,
            models,
        })
    }

    fn changed(&self, project_id: &str, extension_id: &str, panel_id: &str, revision: u64) {
        let Some(hub) = self.hub.upgrade() else {
            return;
        };
        let data = json!({
            "projectId": project_id,
            "extensionId": extension_id,
            "panelId": panel_id,
            "revision": revision,
        });
        hub.publish("extensions.panels.changed", data);
    }
}
