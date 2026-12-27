//! The `configuration.*` namespace of one conversation: it checks files an agent edited by
//! hand, activates the valid ones and explains the policy. It writes no file and never
//! grants trust. Port of `configuration-agent-port.ts` and `conversation-view.ts`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nerve_contracts::SupervisionDecision;
use serde_json::{Value, json};

use super::{ResourceContext, ResourceRegistry};
use crate::agent::documents::Target;
use crate::agent::service::{AgentService, Effective};
use crate::error::{ConfigError, Result};
use crate::permissions::{AdmissionRequest, Decision, PermissionSource};
use crate::ports::{BuiltinTools, ToolFacts};

/// The models of the catalog and the user's custom ones: `{provider, modelId, name, input,
/// contextWindow, maxOutputTokens, supportedThinkingLevels}`.
pub type Models = Arc<dyn Fn() -> Vec<Value> + Send + Sync>;

/// What every conversation's port shares.
#[derive(Clone)]
pub struct ConfigurationTools {
    pub home: PathBuf,
    pub agents: AgentService,
    pub permissions: PermissionSource,
    pub registry: Arc<ResourceRegistry>,
    pub tools: Arc<dyn BuiltinTools>,
    pub models: Models,
}

/// The conversation a port is for.
#[derive(Debug, Clone)]
pub struct ViewContext {
    pub conversation_id: String,
    pub project_id: String,
    pub project_dir: PathBuf,
    pub cwd: String,
}

impl ConfigurationTools {
    fn context(&self, view: &ViewContext, scope: &str) -> ResourceContext {
        ResourceContext {
            project_scope: scope == "project",
            project_id: Some(view.project_id.clone()),
            project_directory: Some(view.project_dir.clone()),
            conversation_id: Some(view.conversation_id.clone()),
        }
    }

    /// `filter` is `{kind?, scope?, state?}`.
    pub async fn list(&self, view: &ViewContext, filter: &Value) -> Value {
        let scopes: &[&str] = match filter["scope"].as_str() {
            Some("project") => &["project"],
            None => &["user", "project"],
            Some(_) => &["user"],
        };
        let mut found = Vec::new();
        for scope in scopes {
            found.extend(self.registry.list(&self.context(view, scope)).await);
        }
        found.retain(|resource| {
            ["kind", "scope", "state"]
                .iter()
                .all(|key| filter[*key].is_null() || resource[*key] == filter[*key])
        });
        json!({"resources": found})
    }

    pub async fn check(&self, view: &ViewContext, scope: &str) -> Value {
        json!({"resources": self.registry.check(&self.context(view, scope)).await})
    }

    pub async fn reload(&self, view: &ViewContext, scope: &str) -> Value {
        json!({"resources": self.registry.reload(&self.context(view, scope)).await})
    }

    /// The user's scoped models for the project, with capabilities.
    async fn scoped_models(&self, project_id: &str) -> Result<Vec<Value>> {
        let preferences = self.agents.creation_preferences(Some(project_id)).await?;
        if preferences["status"] != "available" {
            return Ok(Vec::new());
        }
        let known = (self.models)();
        let scoped = preferences["overrides"]["scopedModels"].as_array();
        Ok(scoped
            .into_iter()
            .flatten()
            .map(|selected| {
                let found = known.iter().find(|model| {
                    model["provider"] == selected["provider"]
                        && model["modelId"] == selected["modelId"]
                });
                match found {
                    Some(model) => json!({
                        "provider": selected["provider"],
                        "modelId": selected["modelId"],
                        "name": model["name"],
                        "input": model["input"],
                        "contextWindow": model["contextWindow"],
                        "maxOutputTokens": model["maxOutputTokens"],
                        "reasoningLevels": model["supportedThinkingLevels"],
                    }),
                    None => selected.clone(),
                }
            })
            .collect())
    }

    pub async fn describe(&self, view: &ViewContext) -> Result<Value> {
        let mut base = json!({
            "conversationId": view.conversation_id,
            "projectDirectory": view.project_dir.to_string_lossy(),
            "home": self.home.to_string_lossy(),
            "scopedModels": self.scoped_models(&view.project_id).await?,
        });
        match self.agents.effective(&view.conversation_id).await? {
            Effective::Unavailable { diagnostics, .. } => {
                let target = self.agents.target(&view.conversation_id).await?;
                let child = matches!(target, Target::Conversation { child: true, .. });
                base["role"] = if child { "child" } else { "lead" }.into();
                let problems: Vec<String> = diagnostics
                    .iter()
                    .map(|issue| {
                        format!(
                            "{}: {}",
                            issue["document"].as_str().unwrap_or_default(),
                            issue["code"].as_str().unwrap_or_default()
                        )
                    })
                    .collect();
                base["problem"] = format!(
                    "The agent configuration cannot be resolved ({}). Run configuration.check for both scopes.",
                    problems.join("; ")
                )
                .into();
            }
            Effective::Available {
                child,
                resolution,
                sources,
                ..
            } => {
                base["role"] = if child { "child" } else { "lead" }.into();
                let resolved = resolution.to_json();
                let settings = &resolved["settings"];
                let selected = |mut value: Value, pointer: &str| {
                    let found = &resolved["provenance"][pointer];
                    if !found.is_null() {
                        let mut by = json!({"source": found["source"]});
                        if found["profile"].is_string() {
                            by["profile"] = found["profile"].clone();
                        }
                        value["selectedBy"] = by;
                    }
                    value
                };
                if settings["permissionRuleSetId"].is_string() {
                    let rules = json!({"id": settings["permissionRuleSetId"]});
                    base["ruleSet"] = selected(rules, "/permissionRuleSetId");
                }
                if settings["model"].is_object() {
                    base["model"] = selected(settings["model"].clone(), "/model");
                }
                let applied = sources
                    .iter()
                    .find(|layer| layer.target.name() == "conversation")
                    .map(|layer| &layer.document["appliedProfile"]);
                if let Some(applied) = applied.filter(|profile| profile.is_object()) {
                    base["profile"] = json!({
                        "name": applied["name"],
                        "source": applied["source"],
                        "requirements": applied["requirements"],
                    });
                }
            }
        }
        Ok(base)
    }

    fn known(&self, project_dir: &Path) -> Vec<ToolFacts> {
        self.tools.known_tools(Some(project_dir))
    }

    pub fn tools(&self, view: &ViewContext) -> Value {
        let mut facts = self.known(&view.project_dir);
        facts.sort_by(|a, b| {
            (a.name.to_lowercase(), &a.name).cmp(&(b.name.to_lowercase(), &b.name))
        });
        let tools: Vec<Value> = facts
            .into_iter()
            .map(|tool| {
                let mut entry = json!({
                    "name": tool.name,
                    "kind": tool.kind,
                    "groups": tool.groups,
                    "baseRisk": tool.base_risk,
                    "primaryArguments": tool.primary_arguments,
                    "targetKinds": tool.target_kinds,
                });
                if let Some(extension) = tool.extension_id {
                    entry["extension"] = extension.into();
                }
                entry
            })
            .collect();
        json!({"tools": tools})
    }

    /// What the policy would decide about a call, without making it.
    pub async fn explain(&self, view: &ViewContext, tool: &str, args: Value) -> Result<Value> {
        let known = self.known(&view.project_dir);
        if !known.iter().any(|facts| facts.name == tool) {
            let near = known
                .iter()
                .find(|facts| facts.name.to_lowercase() == tool.to_lowercase());
            return Err(ConfigError::msg(match near {
                Some(near) => format!(
                    "No tool is named \"{tool}\"; names are case-sensitive. Use \"{}\".",
                    near.name
                ),
                None => format!(
                    "No tool is named \"{tool}\". Take the name from configuration.tools.list()."
                ),
            }));
        }
        let prepared = self
            .permissions
            .prepare(AdmissionRequest {
                tool_call_id: "configuration-explain".into(),
                conversation_id: view.conversation_id.clone(),
                tool_name: tool.to_owned(),
                args,
                cwd: view.cwd.clone(),
                target: json!({}),
                capture_id: None,
            })
            .await?;
        let supervision = match prepared.check() {
            Decision::Blocked(request) => {
                let request = serde_json::to_value(request).unwrap_or_default();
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
                return Ok(json!({"decision": "blocked", "reason": format!(
                    "The policy cannot be evaluated: {}. Run configuration.check for both scopes.",
                    issues.join("; ")
                )}));
            }
            Decision::Stale => {
                return Ok(json!({"decision": "blocked",
                    "reason": "The configuration changed while it was read. Call explain again."}));
            }
            Decision::Policy { supervision, .. } => supervision,
        };
        let decision = match supervision.decision {
            SupervisionDecision::Approval => json!("prompt"),
            decision => json!(decision),
        };
        let mut result = json!({"decision": decision});
        if let Some(reason) = &supervision.reason {
            result["reason"] = reason.clone().into();
        }
        if let Some(risk) = &supervision.effective_risk {
            result["effectiveRisk"] = json!(risk);
        }
        if let Some(rule) = &supervision.matched_rule {
            result["rule"] = rule.clone();
        }
        if let Some(id) = supervision.authority["ruleSetId"].as_str() {
            result["ruleSetId"] = id.into();
        }
        if let Some(operations) = &supervision.operations {
            result["operations"] = json!(operations);
        }
        Ok(result)
    }
}
