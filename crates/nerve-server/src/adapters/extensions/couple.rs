//! Joins extensions and MCP to the server once its services exist: what their changes
//! invalidate, who is told, and the reviews of `configuration.decide`.

use std::sync::Arc;

use nerve_config::agent::documents::Target;
use nerve_config::agent::service::AgentService;
use nerve_config::review::ReviewSource;
use nerve_extensions::mcp::service::Service;
use nerve_extensions::personal::Panels;
use nerve_protocol::ports::NoticeSink;
use serde_json::json;

use super::{ExtensionResources, McpServerResources};
use super::{ExtensionReview, Extensions, McpServerReview, mcp, panels};
use crate::effects::Effects;
use crate::ws::hub::Hub;

impl Extensions {
    /// Called once, before the configuration operations are built.
    pub fn couple(
        &self,
        agents: &AgentService,
        hub: &Arc<Hub>,
        effects: &Arc<Effects>,
    ) -> Vec<Arc<dyn ReviewSource>> {
        let service = Arc::new(Service::new(
            self.mcp.clone(),
            Arc::new(mcp::Settings {
                agents: agents.clone(),
                catalog: self.mcp_catalog.clone(),
                trust: self.trust.clone(),
                facts: self.host.facts.clone(),
                hub: hub.clone(),
                effects: effects.clone(),
            }),
            self.home.clone(),
        ));
        let _ = self.mcp_service.set(service.clone());
        let ports = panels::Ports {
            host: self.host.clone(),
            hub: Arc::downgrade(hub),
        };
        let panels = Panels::new(self.catalog.clone(), Arc::new(ports));
        let _ = self.panels.set(Arc::new(panels));

        // Weak: these outlive nothing, and `effects` holds the extensions.
        let (notices, fence) = (hub.clone(), Arc::downgrade(effects));
        self.settings.subscribe(Arc::new(move |target| {
            // A conversation's own file is written while that conversation is created,
            // so it cannot invalidate that creation.
            if !matches!(target, Target::Conversation { .. })
                && let Some(effects) = fence.upgrade()
            {
                effects.resources.bump();
            }
            notices.publish("extensions.changed", json!({ "scope": target.to_json() }));
        }));
        let (notices, fence) = (hub.clone(), Arc::downgrade(effects));
        self.catalog.subscribe(Arc::new(move || {
            if let Some(effects) = fence.upgrade() {
                effects.resources.bump();
            }
            // Consent, the switch and reloads change what every non-conversation view lists.
            let data = json!({ "scope": { "scope": "user" } });
            notices.publish("extensions.changed", data);
        }));
        effects.bind_extensions(self.clone());

        vec![
            Arc::new(ExtensionReview {
                catalog: self.catalog.clone(),
                facts: self.host.facts.clone(),
                trust: self.trust.clone(),
            }),
            Arc::new(McpServerReview {
                service,
                facts: self.host.facts.clone(),
                trust: self.trust.clone(),
            }),
        ]
    }

    pub(crate) fn bound_to(&self, effects: &Arc<Effects>) {
        let _ = self.effects.set(Arc::downgrade(effects));
    }

    /// What `configuration.*` lists of MCP servers.
    pub fn mcp_resources(&self) -> Box<McpServerResources> {
        Box::new(McpServerResources(self.mcp.clone()))
    }

    /// What `configuration.*` lists of extensions.
    pub fn extension_resources(&self) -> Box<ExtensionResources> {
        Box::new(ExtensionResources {
            catalog: self.catalog.clone(),
            home: self.home.clone(),
        })
    }

    /// Ends the MCP connections and the running extensions.
    pub async fn shutdown(&self) {
        if let Some(panels) = self.panels() {
            panels.shutdown();
        }
        self.mcp.close().await;
    }
}
