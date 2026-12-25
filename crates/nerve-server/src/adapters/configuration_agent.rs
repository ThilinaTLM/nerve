//! The `configuration.*` quick_script namespace for one conversation: what is
//! configured and in effect, why a call is allowed or prompted, and checking and
//! activating files an agent edited by hand. It writes no file and never grants
//! trust; each owner validates its own resources through its provider.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::agent::service::AgentService;
use nerve_config::permissions::{AdmissionRequest, Decision, PermissionSource};
use nerve_config::ports::{ConversationFacts, ConversationRef};
use nerve_config::resources::{ResourceContext, ResourceRegistry};
use nerve_core::ports::HostCall;
use nerve_extensions::quick::{HostErrorCode, SdkError};
use nerve_extensions::runtime::ports::ConfigurationAgent;
use nerve_tools::catalog::Catalog;
use serde_json::{Map, Value, json};

use super::accounts::ProviderSettings;
use super::facts::Facts;
use super::models::Catalogue;

/// What every conversation's namespace reads.
pub struct ConfigurationView {
    pub home: PathBuf,
    pub agents: AgentService,
    pub permissions: PermissionSource,
    pub facts: Arc<Facts>,
    pub tools: Arc<Catalog>,
    pub models: Catalogue,
    pub providers: Arc<ProviderSettings>,
    pub resources: Arc<ResourceRegistry>,
}

pub struct ConversationConfiguration {
    view: Arc<ConfigurationView>,
    conversation_id: String,
    project_directory: String,
    cwd: String,
}

impl ConversationConfiguration {
    pub fn new(view: Arc<ConfigurationView>, call: &HostCall) -> Self {
        ConversationConfiguration {
            view,
            conversation_id: call.conversation_id.clone(),
            project_directory: call.project_dir.clone(),
            cwd: call.cwd.clone(),
        }
    }
}

type Answer = Result<Value, SdkError>;

fn failed(error: impl std::fmt::Display) -> SdkError {
    SdkError::new(HostErrorCode::ServerError, error.to_string())
}

fn set(object: &mut Value, key: &str, value: Value) {
    if !value.is_null() {
        object[key] = value;
    }
}

impl ConversationConfiguration {
    /// Every built-in, registered and project tool, without duplicates.
    fn tool_names(&self) -> Vec<String> {
        let catalog = &self.view.tools;
        let mut names: Vec<String> = Vec::new();
        let scoped = catalog.scoped(&self.project_directory);
        for definition in catalog.all().iter().chain(scoped.iter()) {
            if !names.contains(&definition.name) {
                names.push(definition.name.clone());
            }
        }
        names
    }

    async fn conversation(&self) -> Result<ConversationRef, SdkError> {
        ConversationFacts::conversation(self.view.facts.as_ref(), &self.conversation_id)
            .await
            .map_err(|error| failed(error.0))?
            .ok_or_else(|| failed("Conversation not found"))
    }

    /// The user's scoped models for the project, with their capabilities.
    async fn scoped_models(&self, project_id: &str) -> Result<Vec<Value>, SdkError> {
        let preferences = self.view.agents.creation_preferences(Some(project_id));
        let preferences = preferences.await.map_err(failed)?;
        if preferences["status"] != "available" {
            return Ok(Vec::new());
        }
        let known = self.view.models.listed(&self.view.providers.document());
        let scoped = preferences["overrides"]["scopedModels"].as_array();
        Ok(scoped
            .into_iter()
            .flatten()
            .map(|selected| {
                let (provider, model_id) = (&selected["provider"], &selected["modelId"]);
                let mut entry = json!({ "provider": provider, "modelId": model_id });
                let model = known
                    .iter()
                    .find(|model| *provider == model.provider && *model_id == model.model_id);
                if let Some(model) = model {
                    entry["name"] = json!(model.name);
                    entry["input"] = json!(model.input);
                    entry["contextWindow"] = json!(model.context_window);
                    entry["maxOutputTokens"] = json!(model.max_output_tokens);
                    entry["reasoningLevels"] = json!(model.supported_thinking_levels);
                }
                entry
            })
            .collect())
    }

    fn contexts(&self, project_id: &str, project_scope: bool) -> ResourceContext {
        ResourceContext {
            project_scope,
            project_id: Some(project_id.to_owned()),
            project_directory: Some(PathBuf::from(&self.project_directory)),
            conversation_id: Some(self.conversation_id.clone()),
        }
    }
}

#[async_trait]
impl ConfigurationAgent for ConversationConfiguration {
    async fn describe(&self) -> Answer {
        let owner = self.conversation().await?;
        let mut described = json!({
            "conversationId": self.conversation_id,
            "projectDirectory": self.project_directory,
            "home": Path::new(&self.view.home).to_string_lossy(),
            "scopedModels": self.scoped_models(&owner.project_id).await?,
        });
        let view = self.view.agents.effective_view(&self.conversation_id);
        let view = view.await.map_err(failed)?;
        if view["status"] != "available" {
            let issues: Vec<String> = view["diagnostics"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|issue| {
                    format!(
                        "{}: {}",
                        issue["document"].as_str().unwrap_or_default(),
                        issue["code"].as_str().unwrap_or_default()
                    )
                })
                .collect();
            described["role"] = json!(if owner.parent_id.is_some() {
                "child"
            } else {
                "lead"
            });
            described["problem"] = json!(format!(
                "The agent configuration cannot be resolved ({}). Run configuration.check for both scopes.",
                issues.join("; ")
            ));
            return Ok(described);
        }
        let settings = &view["resolution"]["settings"];
        let selected_by = |mut value: Value, pointer: &str| {
            let found = &view["resolution"]["provenance"][pointer];
            if found.is_object() {
                let mut origin = json!({ "source": found["source"] });
                set(&mut origin, "profile", found["profile"].clone());
                value["selectedBy"] = origin;
            }
            value
        };
        described["role"] = view["role"].clone();
        if let Some(id) = settings["permissionRuleSetId"]
            .as_str()
            .filter(|id| !id.is_empty())
        {
            described["ruleSet"] = selected_by(json!({ "id": id }), "/permissionRuleSetId");
        }
        if settings["model"].is_object() {
            described["model"] = selected_by(settings["model"].clone(), "/model");
        }
        let applied = view["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|source| source["scope"]["scope"] == "conversation")
            .map(|source| &source["document"]["appliedProfile"]);
        if let Some(applied) = applied.filter(|applied| applied.is_object()) {
            described["profile"] = json!({
                "name": applied["name"],
                "source": applied["source"],
                "requirements": applied["requirements"],
            });
        }
        Ok(described)
    }

    async fn list(&self, filter: Map<String, Value>) -> Answer {
        let owner = self.conversation().await?;
        let text = |key: &str| filter.get(key).and_then(Value::as_str);
        let scopes: &[bool] = match text("scope") {
            Some("project") => &[true],
            None => &[false, true],
            Some(_) => &[false],
        };
        let mut found = Vec::new();
        for project_scope in scopes {
            let context = self.contexts(&owner.project_id, *project_scope);
            found.extend(self.view.resources.list(&context).await);
        }
        found.retain(|resource| {
            ["kind", "scope", "state"]
                .into_iter()
                .all(|key| text(key).is_none_or(|wanted| resource[key] == wanted))
        });
        Ok(json!({ "resources": found }))
    }

    async fn tools(&self) -> Answer {
        let directory = &self.project_directory;
        let mut tools: Vec<(String, Value)> = Vec::new();
        for name in self.tool_names() {
            let Some(definition) = self.view.tools.definition(&name, Some(directory)) else {
                continue;
            };
            let descriptor = serde_json::to_value(definition.descriptor()).map_err(failed)?;
            let mut tool = json!({
                "name": name,
                "kind": descriptor["kind"],
                "groups": descriptor["groups"],
                "baseRisk": descriptor["baseRisk"],
                "primaryArguments": descriptor["primaryArguments"],
                "targetKinds": descriptor["targetKinds"],
            });
            if let Some(extension) = &definition.extension {
                tool["extension"] = json!(extension.id);
            }
            tools.push((name, tool));
        }
        tools.sort_by(|a, b| nerve_compat::order::locale_compare(&a.0, &b.0));
        let tools: Vec<Value> = tools.into_iter().map(|(_, tool)| tool).collect();
        Ok(json!({ "tools": tools }))
    }

    async fn explain(&self, tool: &str, args: Map<String, Value>) -> Answer {
        let known = self.tool_names();
        if !known.iter().any(|name| name == tool) {
            let near = known
                .iter()
                .find(|name| name.to_lowercase() == tool.to_lowercase());
            return Err(failed(match near {
                Some(near) => format!(
                    "No tool is named \"{tool}\"; names are case-sensitive. Use \"{near}\"."
                ),
                None => format!(
                    "No tool is named \"{tool}\". Take the name from configuration.tools.list()."
                ),
            }));
        }
        let admission = self.view.permissions.prepare(AdmissionRequest {
            tool_call_id: "configuration-explain".into(),
            conversation_id: self.conversation_id.clone(),
            tool_name: tool.to_owned(),
            args: Value::Object(args),
            cwd: self.cwd.clone(),
            target: json!({}),
            capture_id: None,
        });
        let supervision = match admission.await.map_err(failed)?.check() {
            Decision::Blocked(request) => {
                let request = serde_json::to_value(request).map_err(failed)?;
                let issues: Vec<String> = request["diagnostics"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|issue| {
                        format!(
                            "{} ({})",
                            issue["path"].as_str().unwrap_or_default(),
                            issue["code"].as_str().unwrap_or_default()
                        )
                    })
                    .collect();
                return Ok(json!({
                    "decision": "blocked",
                    "reason": format!(
                        "The policy cannot be evaluated: {}. Run configuration.check for both scopes.",
                        issues.join("; ")
                    ),
                }));
            }
            Decision::Stale => {
                return Ok(json!({
                    "decision": "blocked",
                    "reason": "The configuration changed while it was read. Call explain again.",
                }));
            }
            Decision::Policy { supervision, .. } => {
                serde_json::to_value(supervision).map_err(failed)?
            }
        };
        let mut explained = json!({ "decision": supervision["decision"] });
        if explained["decision"] == "approval" {
            explained["decision"] = json!("prompt");
        }
        set(&mut explained, "reason", supervision["reason"].clone());
        set(
            &mut explained,
            "effectiveRisk",
            supervision["effectiveRisk"].clone(),
        );
        set(&mut explained, "rule", supervision["matchedRule"].clone());
        set(
            &mut explained,
            "ruleSetId",
            supervision["authority"]["ruleSetId"].clone(),
        );
        set(
            &mut explained,
            "operations",
            supervision["operations"].clone(),
        );
        Ok(explained)
    }

    async fn check(&self, scope: &str) -> Answer {
        let owner = self.conversation().await?;
        let context = self.contexts(&owner.project_id, scope == "project");
        Ok(json!({ "resources": self.view.resources.check(&context).await }))
    }

    async fn reload(&self, scope: &str) -> Answer {
        let owner = self.conversation().await?;
        let context = self.contexts(&owner.project_id, scope == "project");
        Ok(json!({ "resources": self.view.resources.reload(&context).await }))
    }
}
