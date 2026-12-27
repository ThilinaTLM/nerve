//! What a tool call needs of the extensions before it is approved: whether an extension tool
//! is offered at all, and what an approval of `quick_script` or an extension tool is bound to
//! besides the settings. Port of `assertExtensionToolOffered` and `selectedAccountsTarget` of
//! `core-host/extensions/`.

use std::path::Path;
use std::sync::Arc;

use nerve_contracts::{AccountKind, PlatformUse};
use nerve_core::ports::{HostCall, PortError, PortResult};
use nerve_extensions::host::{Extension, ExtensionSession, Progress, derive, kinds_for_use};
use nerve_extensions::quick::{Availability, RunEnv, RunHost};
use nerve_extensions::runtime::ports::RunPorts;
use nerve_tools::catalog::ToolDefinition;
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use super::{Host, state_of};

/// What the target of a `quick_script` or extension tool approval holds.
pub struct ExtensionTarget {
    /// `resolution.extensions`.
    pub extensions: Value,
    /// By extension and `account` setting, the selected account without its credential.
    pub accounts: Value,
}

fn not_enabled(message: String) -> PortError {
    PortError {
        message,
        details: Some(json!({ "code": "TOOL_NOT_ENABLED" })),
        cancelled: false,
    }
}

impl Host {
    /// The catalog's definition of a tool at a project.
    pub fn definition(&self, name: &str, project_dir: &str) -> Option<Arc<ToolDefinition>> {
        self.tools.definition(name, Some(project_dir))
    }

    /// `None` for every other tool: their approvals must not end with an extension edit.
    /// `from_extension` is set when the tool catalog has `name` as an extension's tool.
    pub async fn approval_target(
        &self,
        call: &HostCall,
        project_id: &str,
        from_extension: bool,
    ) -> PortResult<Option<ExtensionTarget>> {
        let name = call.tool_name.as_str();
        let quick_script = name == "quick_script";
        if !quick_script && !from_extension {
            return Ok(None);
        }
        let project_dir = Path::new(&call.project_dir);
        let composed = self.catalog.compose(Some(project_dir)).await;
        let extensions = &composed.extensions;
        let offering = extensions.iter().any(|e| e.tool(name).is_some());
        // A tool another project's extension contributed is in the catalog, not offered here.
        if !quick_script && !offering {
            return Err(not_enabled(format!(
                "{name}: not available in this project"
            )));
        }
        let resolution = self
            .resolution(call, project_id)
            .await
            .map_err(PortError::new)?;
        if !quick_script {
            self.assert_offered(call, project_id, extensions, &resolution)
                .await?;
        }
        let accounts = self
            .selected_accounts(project_id, extensions, &resolution)
            .await?;
        Ok(Some(ExtensionTarget {
            extensions: resolution["extensions"].clone(),
            accounts,
        }))
    }

    /// Refuses a model's call to a tool of an extension that is not set up, before anyone is
    /// asked to approve it; the error says why and what to fix.
    async fn assert_offered(
        &self,
        call: &HostCall,
        project_id: &str,
        extensions: &[Arc<Extension>],
        resolution: &Value,
    ) -> PortResult<()> {
        let project_dir = Path::new(&call.project_dir);
        let engine = self
            .engine
            .get()
            .and_then(std::sync::Weak::upgrade)
            .ok_or_else(|| PortError::new("The script engine is stopped."))?;
        let ports = self
            .scope(project_id, resolution.clone())
            .map_err(PortError::new)?
            .ports;
        let registry = engine
            .registry(Some(project_dir))
            .await
            .map_err(PortError::new)?;
        let silent: Progress = Arc::new(|_, _| false);
        let session = ExtensionSession::new(ports.clone(), engine.runtime.web.clone(), silent);
        let mut run_ports = RunPorts::default();
        run_ports.extension_host = Some(session.clone());
        let host = RunHost {
            cwd: project_dir.to_path_buf(),
            conversation_dir: None,
            availability: Default::default(),
            ports: run_ports,
        };
        let env = RunEnv::new(host, registry, CancellationToken::new());
        let derived = derive(
            extensions,
            |id| state_of(resolution, id),
            &ports,
            &env,
            &session,
            true,
        )
        .await;
        session.dispose().await;
        let name = call.tool_name.as_str();
        let state = derived.tools.get(name);
        if state.is_some_and(Availability::usable) {
            return Ok(());
        }
        let reason = state.map(|state| state.reason.as_str()).unwrap_or_default();
        let reason = if reason.is_empty() {
            "its extension is not set up."
        } else {
            reason
        };
        let fix = state.map(|state| state.fix.as_str()).unwrap_or_default();
        let message = format!("{name}: not available; {reason} {fix}");
        Err(not_enabled(nerve_compat::text::trim(&message).to_owned()))
    }

    /// For every enabled extension, the account each `account` setting selects, with its
    /// non-secret fields. Switching the account, or its site, ends the approval.
    async fn selected_accounts(
        &self,
        project_id: &str,
        extensions: &[Arc<Extension>],
        resolution: &Value,
    ) -> PortResult<Value> {
        let service = self.accounts().map_err(PortError::new)?;
        let reader = service.reader(Some(project_id));
        let mut target = Map::new();
        for extension in extensions {
            let Some(state) = state_of(resolution, &extension.id).filter(|state| state.enabled)
            else {
                continue;
            };
            let mut selected = Map::new();
            for (field, declared) in &extension.settings.fields {
                let field: &str = field;
                let declared = serde_json::to_value(declared)
                    .map_err(|error| PortError::new(error.to_string()))?;
                if declared["type"] != "account" {
                    continue;
                }
                let id = state.settings.get(field).and_then(Value::as_str);
                let Some(id) = id.filter(|id| !id.is_empty()) else {
                    continue;
                };
                let platform_use: Option<&PlatformUse> = declared["platform"]
                    .as_str()
                    .and_then(|platform| extension.uses.iter().find(|u| u.platform == platform));
                let kinds: Vec<String> = match platform_use {
                    Some(used) => {
                        let known: Vec<AccountKind> = reader
                            .platform_kinds(&used.platform)
                            .iter()
                            .filter_map(|kind| serde_json::from_value((**kind).clone()).ok())
                            .chain(extension.accounts.iter().cloned())
                            .collect();
                        kinds_for_use(&known, used)
                            .into_iter()
                            .map(|kind| kind.kind.clone())
                            .collect()
                    }
                    None => match &declared["kind"] {
                        Value::String(kind) => vec![kind.clone()],
                        Value::Array(kinds) => kinds
                            .iter()
                            .filter_map(|kind| kind.as_str().map(str::to_owned))
                            .collect(),
                        _ => Vec::new(),
                    },
                };
                // A value saved at user scope can select user-level accounts only.
                let source = &resolution["extensions"][&extension.id]["fields"][field]["source"];
                let user_level_only = source["layer"] == "user";
                let mut account = None;
                for kind in &kinds {
                    account = reader
                        .get(kind, id, user_level_only)
                        .await
                        .map_err(|error| PortError::new(error.to_string()))?;
                    if account.is_some() {
                        break;
                    }
                }
                let entry = match account {
                    Some(account) => json!({
                        "id": account.id,
                        "kind": account.kind,
                        "name": account.name,
                        "fields": account.fields,
                        "level": account.level,
                    }),
                    None => json!({ "id": id, "missing": true }),
                };
                selected.insert(field.to_owned(), entry);
            }
            if !selected.is_empty() {
                target.insert(extension.id.clone(), Value::Object(selected));
            }
        }
        Ok(Value::Object(target))
    }
}
