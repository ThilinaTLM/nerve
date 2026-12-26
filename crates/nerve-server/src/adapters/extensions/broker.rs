//! Admits the calls a script makes through the permission system of the turn, and tells a
//! script how an extension fares. Port of `core-host/quick-script-broker.ts` and
//! `extension-catalog/agent-status.ts`.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::ports::ExtensionCatalog;
use nerve_contracts::{SupervisionDecision, ToolCallOrigin, ToolRisk};
use nerve_core::ports::{AdmissionDecision, AdmissionInput, HostCall, Permissions};
use nerve_extensions::catalog::Catalog;
use nerve_extensions::engine::Engine;
use nerve_extensions::quick::{HostErrorCode, NestedAuthorizer, NestedRequest, SdkError};
use nerve_extensions::runtime::ports::ExtensionAgent;
use nerve_extensions::script::{ScriptRisk, classify_arguments};
use nerve_tools::catalog::Catalog as ToolCatalog;
use nerve_tools::compat_js::PolicyHost;
use serde_json::{Map, Value, json};

const MAX_STALE_RETRIES: usize = 5;
/// The direct tools a script may be authorized as.
const BROKERABLE: [&str; 7] = ["bash", "read", "write", "edit", "find", "grep", "web_fetch"];

fn denied(message: String) -> SdkError {
    SdkError::new(HostErrorCode::Denied, message)
}

/// The effective risk of one direct tool call on the script scale.
fn script_risk_of(risk: ToolRisk) -> ScriptRisk {
    match serde_json::to_value(risk)
        .ok()
        .as_ref()
        .and_then(Value::as_str)
    {
        Some("read" | "interaction") => ScriptRisk::Read,
        Some("external_read") => ScriptRisk::ExternalRead,
        Some("workspace_write") => ScriptRisk::WorkspaceWrite,
        Some("command") => ScriptRisk::ExternalWrite,
        _ => ScriptRisk::Destructive,
    }
}

pub struct Broker {
    engine: Arc<Engine>,
    permissions: Arc<dyn Permissions>,
    tools: Arc<ToolCatalog>,
    policy: PolicyHost,
    tool_call_id: String,
    conversation_id: String,
    project_dir: String,
    cwd: String,
    origin: ToolCallOrigin,
    capture_id: Option<String>,
    cancel: tokio_util::sync::CancellationToken,
    /// Only a person's approval of the script sets the ceiling.
    approved_by_user: bool,
    ceiling: ScriptRisk,
}

impl Broker {
    pub async fn new(
        engine: Arc<Engine>,
        permissions: Arc<dyn Permissions>,
        tools: Arc<ToolCatalog>,
        call: &HostCall,
        approved_by_user: bool,
    ) -> Result<Self, String> {
        let policy = engine.runtime.libraries.clone();
        let ceiling = if call.tool_name == "quick_script" {
            let registry = engine
                .registry(Some(PathBuf::from(&call.project_dir).as_path()))
                .await?;
            let scan = nerve_extensions::quick::Scan {
                registry,
                cwd: PathBuf::from(&call.project_dir),
            };
            classify_arguments(&call.args, &scan).await.risk
        } else {
            tools
                .definition(&call.tool_name, Some(&call.project_dir))
                .map_or(ScriptRisk::Destructive, |definition| {
                    script_risk_of(tools.classify_risk(&policy, &definition, &call.args))
                })
        };
        Ok(Self {
            engine,
            permissions,
            tools,
            policy,
            tool_call_id: call.tool_call_id.clone(),
            conversation_id: call.conversation_id.clone(),
            project_dir: call.project_dir.clone(),
            cwd: call.cwd.clone(),
            origin: call.origin,
            capture_id: call.capture_id.clone(),
            cancel: call.cancel.clone(),
            approved_by_user,
            ceiling,
        })
    }
}

#[async_trait]
impl NestedAuthorizer for Broker {
    async fn authorize(&self, request: NestedRequest) -> Result<(), SdkError> {
        let failed = |error: String| SdkError::new(HostErrorCode::ServerError, error);
        let (tool_name, args, label, risk) = match request {
            NestedRequest::Operation {
                operation,
                targets,
                risk,
            } => {
                let namespace = operation.split('.').next().unwrap_or_default();
                let project = PathBuf::from(&self.project_dir);
                let registry = self
                    .engine
                    .registry(Some(project.as_path()))
                    .await
                    .map_err(failed)?;
                // An operation belongs to a namespace, or to an extension's own direct tool
                // (`<extension>.<tool>`).
                let known = registry.namespace(namespace).is_some() || {
                    let composed = self.engine.catalog.compose(Some(project.as_path())).await;
                    composed.extensions.iter().any(|e| e.id == namespace)
                };
                if namespace.is_empty() || !known {
                    return Err(denied(format!(
                        "{operation}: not available to quick_script"
                    )));
                }
                let args = json!({ "operation": operation, "targets": targets, "risk": risk });
                let joined = targets.join(", ");
                let label = [operation.as_str(), joined.as_str()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" \u{b7} ");
                (
                    "quick_script".to_owned(),
                    args,
                    label,
                    ScriptRisk::from(risk),
                )
            }
            NestedRequest::Tool { tool_name, args } => {
                let definition = BROKERABLE
                    .contains(&tool_name.as_str())
                    .then(|| self.tools.definition(&tool_name, Some(&self.project_dir)))
                    .flatten()
                    .ok_or_else(|| denied(format!("{tool_name}: not available to quick_script")))?;
                let risk =
                    script_risk_of(self.tools.classify_risk(&self.policy, &definition, &args));
                (tool_name.clone(), args, tool_name, risk)
            }
        };
        for _ in 0..=MAX_STALE_RETRIES {
            if self.cancel.is_cancelled() {
                return Err(failed("This operation was aborted".to_owned()));
            }
            let admission = self
                .permissions
                .prepare_admission(AdmissionInput {
                    tool_call_id: self.tool_call_id.clone(),
                    conversation_id: self.conversation_id.clone(),
                    project_dir: self.project_dir.clone(),
                    tool_name: tool_name.clone(),
                    origin: self.origin,
                    args: args.clone(),
                    cwd: self.cwd.clone(),
                    target: json!({
                        "kind": "quick_script_nested",
                        "parentToolName": "quick_script",
                        "toolName": tool_name,
                        "cwd": self.cwd,
                    }),
                    capture_id: self.capture_id.clone(),
                })
                .await
                .map_err(|error| failed(error.message))?;
            let supervision = match admission.check() {
                AdmissionDecision::Stale => continue,
                AdmissionDecision::Blocked(_) => {
                    return Err(denied(format!(
                        "{label}: permission policy is unavailable until its configuration is repaired"
                    )));
                }
                AdmissionDecision::Policy { supervision, .. } => supervision,
            };
            let reason = supervision
                .reason
                .as_ref()
                .filter(|reason| !reason.is_empty());
            let suffix = reason.map_or_else(String::new, |reason| format!(" ({reason})"));
            return match supervision.decision {
                SupervisionDecision::Deny => Err(denied(format!("{label}: denied{suffix}"))),
                SupervisionDecision::Allow => Ok(()),
                SupervisionDecision::Approval if !self.approved_by_user => Err(denied(format!(
                    "{label}: needs {} approval, but the script was allowed by a rule rather than approved{suffix}",
                    risk.describe()
                ))),
                SupervisionDecision::Approval if risk.within(self.ceiling) => Ok(()),
                SupervisionDecision::Approval => Err(denied(format!(
                    "{label}: script was approved for {} operations; this call needs {} approval{suffix}",
                    self.ceiling.describe(),
                    risk.describe()
                ))),
            };
        }
        Err(denied(format!(
            "{label}: permission policy kept changing; retry"
        )))
    }
}

/// `extensions.status(id)` and `extensions.reload(id)`.
pub struct ExtensionStatus {
    pub catalog: Arc<Catalog>,
    pub project_dir: PathBuf,
    pub resolution: Value,
}

impl ExtensionStatus {
    async fn of(&self, id: &str) -> Result<Value, SdkError> {
        let entries = self
            .catalog
            .entries(Some(&self.project_dir))
            .await
            .map_err(|error| SdkError::new(HostErrorCode::ServerError, error.0))?;
        let entries: Vec<Value> = entries
            .iter()
            .filter_map(|entry| serde_json::to_value(entry).ok())
            .filter(|entry| entry["id"] == id)
            .collect();
        let entry = entries
            .iter()
            .find(|entry| entry["state"] != "shadowed")
            .or_else(|| entries.first());
        let Some(entry) = entry else {
            return Ok(json!({
                "id": id, "state": "not_found", "diagnostics": [], "recentErrors": [],
            }));
        };
        let mut out = Map::new();
        out.insert("id".into(), id.into());
        out.insert("state".into(), entry["state"].clone());
        out.insert("source".into(), entry["source"].clone());
        for (from, to) in [
            ("path", "folder"),
            ("version", "version"),
            ("sdkVersion", "sdkVersion"),
        ] {
            if entry[from].as_str().is_some_and(|value| !value.is_empty())
                || entry[from].is_number()
            {
                out.insert(to.into(), entry[from].clone());
            }
        }
        let state = entry["state"].as_str().unwrap_or_default();
        let consent = match state {
            _ if entry["source"] == "builtin" => "not_required",
            "pending_consent" if entry["trustState"] == "declined" => "declined",
            "pending_consent" => "needs_review",
            "enabled" => "granted",
            _ => "unknown",
        };
        out.insert("consent".into(), consent.into());
        if state == "enabled" {
            let switch = match self.resolution["extensions"][id]["enabled"]["value"].as_bool() {
                Some(true) => "on",
                Some(false) => "off",
                None => "unknown",
            };
            out.insert("switch".into(), switch.into());
        }
        out.insert("diagnostics".into(), entry["diagnostics"].clone());
        let errors = serde_json::to_value(self.catalog.errors.recent(id)).unwrap_or_default();
        out.insert("recentErrors".into(), errors);
        Ok(Value::Object(out))
    }
}

#[async_trait]
impl ExtensionAgent for ExtensionStatus {
    async fn reload(&self, id: &str) -> Result<Value, SdkError> {
        self.catalog
            .reload(Some(id))
            .await
            .map_err(|error| SdkError::new(HostErrorCode::ServerError, error.0))?;
        self.of(id).await
    }

    async fn status(&self, id: &str) -> Result<Value, SdkError> {
        self.of(id).await
    }
}

#[cfg(test)]
#[path = "tests/broker.rs"]
mod tests;
