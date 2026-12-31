//! MCP in the server: the user's decisions as the catalog and the settings operations read
//! and write them.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::ConfigError;
use nerve_config::agent::documents::Target;
use nerve_config::agent::resources::{Layers, ResourceSource, ResourceValues};
use nerve_config::agent::service::{AgentService, Effective};
use nerve_config::fence::Fence;
use nerve_config::ports::{McpNames, ProjectLookup};
use nerve_config::store::Health;
use nerve_config::trust::TrustStore;
use nerve_contracts::{McpGrantSnapshot, TrustDecision, TrustState, TrustedResourceKind};
use nerve_extensions::mcp::catalog::{Catalog, Enablement, TrustStore as McpTrustPort};
use nerve_extensions::mcp::names::ServerNames;
use nerve_extensions::mcp::service::ServiceHost;
use nerve_protocol::ports::NoticeSink;
use serde_json::{Value, json};

use crate::adapters::facts::Facts;
use crate::effects::Effects;
use crate::ws::hub::Hub;

pub struct McpTrust(pub TrustStore);

impl McpTrustPort for McpTrust {
    fn state(
        &self,
        _kind: &str,
        project_id: Option<&str>,
        resource_key: &str,
        content_digest: &str,
    ) -> TrustState {
        let kind = TrustedResourceKind::McpServer;
        self.0.state(kind, project_id, resource_key, content_digest)
    }
}

/// The MCP switches of effective settings.
pub fn enablement_of(settings: &Value) -> Enablement {
    let mcp = &settings["mcpServers"];
    Enablement {
        servers: mcp["servers"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, on)| Some((name.clone(), on.as_bool()?)))
            .collect(),
        defaults: mcp["defaults"].as_bool(),
        sources: Default::default(),
    }
}

/// The switches a conversation has now; none when they cannot be resolved.
pub async fn conversation_enablement(agents: &AgentService, conversation_id: &str) -> Enablement {
    match agents.capture_effective(conversation_id).await {
        Ok(captured) => match &captured.view {
            Effective::Available { resolution, .. } => enablement_of(&resolution.settings),
            Effective::Unavailable { .. } => Enablement::default(),
        },
        Err(error) => {
            tracing::warn!(%error, "the MCP switches cannot be read");
            Enablement::default()
        }
    }
}

/// Adds the MCP server names a project's settings can switch to the agent resources.
pub struct McpResources {
    pub inner: Arc<dyn ResourceSource>,
    pub names: Arc<ServerNames>,
    pub facts: Arc<Facts>,
}

#[async_trait]
impl ResourceSource for McpResources {
    async fn ready(&self) {
        self.inner.ready().await;
    }

    async fn prepare(&self, project_id: &str) -> Result<(), ConfigError> {
        self.inner.prepare(project_id).await?;
        if let Some(project) = self.facts.project(project_id) {
            self.names
                .refresh(&project)
                .await
                .map_err(|error| ConfigError::msg(error.0))?;
        }
        Ok(())
    }

    fn capture(&self, project_id: Option<&str>) -> (ResourceValues, Fence) {
        let (mut values, fence) = self.inner.capture(project_id);
        if let Some(id) = project_id {
            values.eligible_mcp_servers = self.names.names(id);
        }
        (values, fence)
    }
}

pub struct Settings {
    pub agents: AgentService,
    pub catalog: Catalog,
    pub trust: TrustStore,
    pub facts: Arc<Facts>,
    pub hub: Arc<Hub>,
    pub effects: Arc<Effects>,
}

#[async_trait]
impl ServiceHost for Settings {
    fn project_directory(&self, project_id: &str) -> Option<PathBuf> {
        let project = self.facts.project(project_id);
        project.map(|project| PathBuf::from(project.directory))
    }

    async fn enablement(&self, project_id: Option<&str>) -> Option<Enablement> {
        let resolved = match project_id {
            Some(id) => {
                let defaults = self.agents.capture_defaults(id).await.ok()?;
                defaults.snapshot.resolve(Layers {
                    user: Some(&defaults.user),
                    project: Some(&defaults.project),
                    ..Layers::default()
                })
            }
            None => {
                let health = self.agents.ensure_loaded(&Target::User).await.ok()?;
                let overrides = match &health {
                    Health::Ready(loaded) | Health::MissingOptional(loaded) => {
                        loaded.document["overrides"].clone()
                    }
                    Health::Unavailable { .. } => return None,
                };
                let mut snapshot = self.agents.snapshot(None, false).await.ok()?;
                let view = self.catalog.load(None).await;
                let names = view.user.servers.iter().map(|s| s.name.clone());
                snapshot.values.eligible_mcp_servers = names.collect();
                snapshot.resolve(Layers {
                    user: Some(&overrides),
                    ..Layers::default()
                })
            }
        };
        let resolved = resolved.ok()?;
        let mut enablement = enablement_of(&resolved.settings);
        for name in enablement.servers.keys() {
            let escaped = name.replace('~', "~0").replace('/', "~1");
            let pointer = format!("/mcpServers/servers/{escaped}");
            let source = resolved.provenance.get(&pointer);
            let source = source.map(|p| p.source.to_owned());
            if let Some(source) = source {
                enablement.sources.insert(name.clone(), source);
            }
        }
        Some(enablement)
    }

    async fn approve(
        &self,
        project_id: Option<&str>,
        name: &str,
        digest: &str,
        grants: McpGrantSnapshot,
    ) -> Result<(), String> {
        let decision: TrustDecision = serde_json::from_value(json!({
            "kind": "mcp_server",
            "projectId": project_id,
            "resourceKey": name,
            "name": null,
            "contentDigest": digest,
            "status": "trusted",
            "grants": grants,
        }))
        .map_err(|error| error.to_string())?;
        self.trust
            .decide(decision, None)
            .await
            .map(drop)
            .map_err(|error| error.to_string())
    }

    async fn forget(&self, project_id: Option<&str>, name: &str) -> Result<(), String> {
        let found = self
            .trust
            .find(TrustedResourceKind::McpServer, project_id, name)
            .map_err(|error| error.to_string())?;
        if let Some(row) = found {
            self.trust
                .delete(row.id)
                .await
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn changed(&self, project_id: Option<&str>) {
        self.effects.resources.bump();
        self.agents.invalidate_resources();
        self.effects.admission_invalidated();
        let scope = match project_id {
            Some(id) => json!({ "scope": "project", "projectId": id }),
            None => json!({ "scope": "user" }),
        };
        self.hub.publish("mcp.changed", json!({ "scope": scope }));
    }
}
