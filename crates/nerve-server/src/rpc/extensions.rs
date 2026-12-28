//! `extensions.*` and `mcp.servers.*`: the operations of the signed-in user's Settings.
//! Agents reach neither.

use nerve_compat::json::WholeNumber as _;
use nerve_config::extensions::{ExtensionSettings, SaveEntry, SaveOutcome, UpTo};
use nerve_config::store::{Expected, MISSING};
use nerve_config::trust::{bytes_digest, state_of, to_trusted_digest};
use nerve_contracts::operations::*;
use nerve_contracts::{
    ApiError, ExtensionPanel, ExtensionPanelRef, ExtensionTarget, ExtensionsPanelsListResult,
    ExtensionsReloadParamsTarget, McpTarget, TrustDecision,
};
use nerve_protocol::ports::{OperationRegistry, Register, RegisterError};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::adapters::extensions::Extensions;

fn failed(error: impl std::fmt::Display) -> ApiError {
    ApiError::internal(error.to_string())
}

fn typed<T: DeserializeOwned>(value: Value) -> Result<T, ApiError> {
    serde_json::from_value(value).map_err(failed)
}

fn object(value: &impl Serialize) -> Result<Value, ApiError> {
    serde_json::to_value(value).map_err(failed)
}

fn project_of(target: &McpTarget) -> Option<&str> {
    match target {
        McpTarget::User => None,
        McpTarget::Project { project_id } => Some(project_id),
    }
}

impl Extensions {
    /// The reply of a save or reset.
    async fn saved(
        &self,
        target: &ExtensionTarget,
        outcome: SaveOutcome,
    ) -> Result<Value, ApiError> {
        Ok(match outcome {
            SaveOutcome::Saved(_) => {
                let view = self.view(target).await.map_err(failed)?;
                json!({ "status": "saved", "view": view })
            }
            SaveOutcome::Conflict => json!({ "status": "conflict" }),
            SaveOutcome::Unavailable => json!({ "status": "unavailable" }),
            SaveOutcome::ReadOnly(message) => {
                json!({ "status": "read-only", "message": message })
            }
            SaveOutcome::Invalid(issues) => {
                let issues: Vec<Value> = issues
                    .into_iter()
                    .map(|issue| {
                        json!({
                            "code": issue.code,
                            "field": issue.field,
                            "message": issue.message,
                        })
                    })
                    .collect();
                json!({ "status": "invalid", "issues": issues })
            }
        })
    }

    async fn save(&self, params: Value) -> Result<Value, ApiError> {
        let wire: ExtensionTarget = typed(params["target"].clone())?;
        let scope = self.scope_of(&wire).await.map_err(failed)?;
        let id = params["id"].as_str().unwrap_or_default().to_owned();
        let locked = if scope.up_to == UpTo::Conversation {
            ExtensionSettings::locked_fields(scope.context.applied_profile.as_ref(), &id)
        } else {
            Vec::new()
        };
        let save = SaveEntry {
            id,
            enabled: params["entry"]["enabled"].as_bool(),
            settings: params["entry"]["settings"].as_object().cloned(),
            locked,
        };
        let outcome = self
            .settings
            .save(&scope.target, expected(&params), &save)
            .await
            .map_err(failed)?;
        self.saved(&wire, outcome).await
    }

    async fn reset(&self, params: Value) -> Result<Value, ApiError> {
        let wire: ExtensionTarget = typed(params["target"].clone())?;
        let scope = self.scope_of(&wire).await.map_err(failed)?;
        let id = params["id"].as_str().unwrap_or_default();
        let fields = typed(params["fields"].clone())?;
        let outcome = self
            .settings
            .reset(&scope.target, expected(&params), id, fields)
            .await
            .map_err(failed)?;
        self.saved(&wire, outcome).await
    }

    async fn trust_project(
        &self,
        project_id: &str,
        expected_digest: &str,
        trusted: bool,
    ) -> Result<Value, ApiError> {
        let wire = ExtensionTarget::Project {
            project_id: project_id.to_owned(),
        };
        let scope = self.scope_of(&wire).await.map_err(failed)?;
        let read = self.settings.read(&scope.target).await.map_err(failed)?;
        let conflict = json!({ "status": "conflict" });
        if read.status == "unavailable" || read.digest == MISSING {
            return Ok(conflict);
        }
        let bytes = tokio::fs::read(&read.path).await.map_err(failed)?;
        if bytes_digest(&bytes) != expected_digest {
            return Ok(conflict);
        }
        // Trust is by exact content, with the digest format of the project agent file.
        let digest = to_trusted_digest(expected_digest);
        let decision: TrustDecision = typed(json!({
            "kind": "capabilities",
            "projectId": project_id,
            "name": "Extension settings",
            "resourceKey": read.path,
            "contentDigest": digest,
            "status": if trusted { "trusted" } else { "rejected" },
        }))?;
        let decided = self.trust.decide(decision, None).await.map_err(failed)?;
        if let Some(effects) = self.effects.get().and_then(std::sync::Weak::upgrade) {
            effects.configuration_published();
        }
        self.settings.reload(&scope.target).await.map_err(failed)?;
        Ok(json!({
            "status": "saved",
            "trustState": state_of(Some(&decided), &digest),
            "view": self.view(&wire).await.map_err(failed)?,
        }))
    }
}

fn expected(params: &Value) -> Expected {
    Expected {
        revision: params["expected"]["revision"]
            .whole_u64()
            .unwrap_or_default(),
        digest: params["expected"]["digest"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    }
}

pub fn register(
    registry: &mut dyn OperationRegistry,
    extensions: &Extensions,
) -> Result<(), RegisterError> {
    let own = extensions.clone();
    registry.handle::<ExtensionsGet, _, _>(move |_, params| {
        let own = own.clone();
        async move { typed(own.view(&params.target).await.map_err(failed)?) }
    })?;
    let own = extensions.clone();
    registry.handle::<ExtensionsSave, _, _>(move |_, params| {
        let own = own.clone();
        async move { typed(own.save(object(&params)?).await?) }
    })?;
    let own = extensions.clone();
    registry.handle::<ExtensionsReset, _, _>(move |_, params| {
        let own = own.clone();
        async move { typed(own.reset(object(&params)?).await?) }
    })?;
    let own = extensions.clone();
    registry.handle::<ExtensionsReload, _, _>(move |_, params| {
        let own = own.clone();
        async move {
            let target = match params.target {
                ExtensionsReloadParamsTarget::User => ExtensionTarget::User,
                ExtensionsReloadParamsTarget::Project { project_id } => {
                    ExtensionTarget::Project { project_id }
                }
            };
            own.catalog.reload_all();
            let view = own.view(&target).await.map_err(failed)?;
            typed(json!({ "status": "saved", "view": view }))
        }
    })?;
    let own = extensions.clone();
    registry.handle::<ExtensionsTrustProject, _, _>(move |_, params| {
        let own = own.clone();
        async move {
            let reply =
                own.trust_project(&params.project_id, &params.expected_digest, params.trusted);
            typed(reply.await?)
        }
    })?;
    register_panels(registry, extensions)?;
    // Installed extensions no longer bring UI; clients still ask.
    registry.handle::<ExtensionsUiContributions, _, _>(|_, _| async {
        typed(json!({
            "baseCssUrl": "/ext-frame/base.css",
            "previews": [],
            "pages": [],
            "panels": [],
        }))
    })?;
    registry.handle::<ExtensionsUiThemes, _, _>(|_, _| async { typed(json!({ "themes": [] })) })?;
    register_mcp(registry, extensions)
}

fn register_panels(
    registry: &mut dyn OperationRegistry,
    extensions: &Extensions,
) -> Result<(), RegisterError> {
    let Some(panels) = extensions.panels() else {
        return Ok(());
    };
    let refused = |message: String| ApiError::new(409, "EXTENSION_UNAVAILABLE", message);
    let own = panels.clone();
    registry.handle::<ExtensionsPanelsList, _, _>(move |_, params| {
        let own = own.clone();
        async move {
            let listed = own.list(&params.project_id).await.map_err(refused)?;
            let panels = listed
                .into_iter()
                .map(|(extension_id, panel)| ExtensionPanel {
                    extension_id,
                    id: panel.id,
                    title: panel.title,
                    icon: panel.icon,
                });
            Ok(ExtensionsPanelsListResult {
                panels: panels.collect(),
            })
        }
    })?;
    let own = panels.clone();
    registry.handle::<ExtensionsPanelsGet, _, _>(move |_, params| {
        let own = own.clone();
        async move {
            let ExtensionPanelRef {
                project_id,
                extension_id,
                panel_id,
            } = params;
            let view = own.get(&project_id, &extension_id, &panel_id).await;
            view.map_err(refused)
        }
    })?;
    let own = panels.clone();
    registry.handle::<ExtensionsPanelsRestart, _, _>(move |_, params| {
        let own = own.clone();
        async move {
            let ExtensionPanelRef {
                project_id,
                extension_id,
                panel_id,
            } = params;
            let view = own.restart(&project_id, &extension_id, &panel_id).await;
            view.map_err(refused)
        }
    })?;
    registry.handle::<ExtensionsPanelsEvent, _, _>(move |_, params| {
        let own = panels.clone();
        async move {
            let view = own
                .event(
                    &params.panel.project_id,
                    &params.panel.extension_id,
                    &params.panel.panel_id,
                    &params.key,
                    params.event,
                    &params.values,
                )
                .await;
            view.map_err(refused)
        }
    })
}

fn register_mcp(
    registry: &mut dyn OperationRegistry,
    extensions: &Extensions,
) -> Result<(), RegisterError> {
    let Some(service) = extensions.mcp_service() else {
        return Ok(());
    };
    let own = service.clone();
    registry.handle::<McpServersList, _, _>(move |_, params| {
        let own = own.clone();
        async move {
            let list = own.list(project_of(&params.target)).await.map_err(failed)?;
            typed(list)
        }
    })?;
    let own = service.clone();
    registry.handle::<McpServersSave, _, _>(move |_, params| {
        let own = own.clone();
        async move {
            let values = object(&params)?;
            let empty = serde_json::Map::new();
            let reply = own
                .save(
                    project_of(&params.target),
                    &params.name,
                    values["entry"].as_object().unwrap_or(&empty),
                    params.previous_name.as_deref(),
                    values["secrets"].as_object().unwrap_or(&empty),
                    values["replaceInvalid"].as_bool().unwrap_or(false),
                )
                .await;
            typed(reply.map_err(failed)?)
        }
    })?;
    let own = service.clone();
    registry.handle::<McpServersRemove, _, _>(move |_, params| {
        let own = own.clone();
        async move {
            let removed = own.remove(project_of(&params.target), &params.name).await;
            typed(json!({ "removed": removed.map_err(failed)? }))
        }
    })?;
    let own = service.clone();
    registry.handle::<McpServersTest, _, _>(move |_, params| {
        let own = own.clone();
        async move {
            let reply = own.test(project_of(&params.target), &params.name).await;
            typed(reply.map_err(failed)?)
        }
    })?;
    let own = service.clone();
    registry.handle::<McpServersDisconnect, _, _>(move |_, params| {
        let own = own.clone();
        async move {
            let done = own
                .disconnect(project_of(&params.target), &params.name)
                .await;
            typed(json!({ "disconnected": done.map_err(failed)? }))
        }
    })?;
    registry.handle::<McpServersReview, _, _>(move |_, params| {
        let own = service.clone();
        async move {
            let reply = own.review(project_of(&params.target), &params.name).await;
            typed(reply.map_err(failed)?)
        }
    })
}
