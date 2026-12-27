//! The resolved extension view of one scope, as Settings shows it. Port of
//! `extension-views.ts` and `extensionMetadata`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nerve_config::agent::documents::Target;
use nerve_config::extensions::{Context, EntryUpgrade, ExtensionSettings, UpTo, upgrade_entry};
use nerve_config::ports::{ConversationFacts, ExtensionCatalog, ProjectLookup};
use nerve_contracts::ExtensionTarget;
use nerve_extensions::host::{Extension, ExtensionSession, Progress, derive};
use nerve_extensions::quick::{Availability, RunEnv, RunHost};
use nerve_extensions::runtime::ports::RunPorts;
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use super::{Extensions, state_of};

fn metadata(extension: &Extension) -> Value {
    let icon = if extension.icon.starts_with("data:") {
        json!({ "type": "svg", "src": extension.icon })
    } else {
        json!({ "type": "lucide", "name": extension.icon })
    };
    let mut permissions = Map::new();
    if !extension.permissions.network.is_empty() {
        permissions.insert("network".into(), json!(extension.permissions.network));
    }
    if !extension.permissions.models.is_empty() {
        permissions.insert("models".into(), json!(extension.permissions.models));
    }
    let namespaces: Vec<Value> = extension
        .namespaces
        .iter()
        .map(|namespace| {
            let mut out = Map::new();
            out.insert("id".into(), namespace.id.clone().into());
            if let Some(label) = namespace.label.as_ref().filter(|l| !l.is_empty()) {
                out.insert("label".into(), label.clone().into());
            }
            match namespace.enabled_by.as_slice() {
                [] => {}
                [one] => {
                    out.insert("enabledBy".into(), one.clone().into());
                }
                many => {
                    out.insert("enabledBy".into(), json!(many));
                }
            }
            if let Some(account) = &namespace.requires.account {
                out.insert("requiresAccount".into(), account.clone().into());
            }
            if namespace.helper {
                out.insert("helper".into(), true.into());
            }
            out.insert("summary".into(), namespace.summary.clone().into());
            Value::Object(out)
        })
        .collect();
    let tools: Vec<Value> = extension
        .tools
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "label": tool.label.as_ref().unwrap_or(&tool.name),
                "description": tool.description,
            })
        })
        .collect();
    json!({
        "id": extension.id,
        "name": extension.name,
        "description": extension.description,
        "icon": icon,
        "source": extension.source,
        "settingsVersion": extension.settings_version,
        "enabledByDefault": extension.enabled_by_default,
        "permissions": permissions,
        "contributes": { "namespaces": namespaces, "tools": tools, "skills": [] },
    })
}

fn availability(state: &Availability) -> Value {
    let mut out = json!({
        "configured": state.configured,
        "available": state.available,
    });
    for (key, text) in [("reason", &state.reason), ("fix", &state.fix)] {
        if !text.is_empty() {
            out[key] = text.clone().into();
        }
    }
    out
}

/// The settings documents a target addresses.
pub struct Scope {
    pub context: Context,
    pub target: Target,
    pub up_to: UpTo,
}

impl Extensions {
    pub async fn scope_of(&self, target: &ExtensionTarget) -> Result<Scope, String> {
        let empty = Context {
            child: false,
            project_id: None,
            conversation_id: None,
            applied_profile: None,
        };
        Ok(match target {
            ExtensionTarget::User => Scope {
                context: empty,
                target: Target::User,
                up_to: UpTo::User,
            },
            ExtensionTarget::Project { project_id } => Scope {
                context: Context {
                    project_id: Some(project_id.clone()),
                    ..empty
                },
                target: Target::Project(project_id.clone()),
                up_to: UpTo::Project,
            },
            ExtensionTarget::Conversation { conversation_id } => {
                let facts = self.host.facts.clone();
                facts.refresh().await.map_err(|error| error.0)?;
                let conversation = facts
                    .conversation(conversation_id)
                    .await
                    .map_err(|error| error.0)?
                    .ok_or("Conversation not found")?;
                let child = conversation.parent_id.is_some();
                let agents = self.host.agents.get();
                let agents = agents.ok_or("The configuration is not ready yet.")?;
                let captured = agents.capture_effective(conversation_id).await;
                let applied = captured
                    .map_err(|error| error.to_string())?
                    .view
                    .conversation_document()
                    .map(|layer| layer.document["appliedProfile"].clone());
                Scope {
                    context: Context {
                        child,
                        project_id: Some(conversation.project_id.clone()),
                        conversation_id: Some(conversation_id.clone()),
                        applied_profile: applied,
                    },
                    target: Target::Conversation {
                        id: conversation_id.clone(),
                        project_id: conversation.project_id,
                        child,
                    },
                    up_to: UpTo::Conversation,
                }
            }
        })
    }

    fn project_directory(&self, project_id: Option<&str>) -> Option<PathBuf> {
        let project = self.host.facts.project(project_id?)?;
        Some(PathBuf::from(project.directory))
    }

    /// `ExtensionsGetResult`.
    pub async fn view(&self, wire: &ExtensionTarget) -> Result<Value, String> {
        let scope = self.scope_of(wire).await?;
        let project_id = scope.context.project_id.as_deref();
        let directory = self.project_directory(project_id);
        // First: the settings definitions of installed extensions come from what is composed.
        self.host.publish(directory.as_deref()).await;
        let composed = self.catalog.compose(directory.as_deref()).await;
        let settings: &ExtensionSettings = &self.settings;
        let resolution = settings
            .resolve(&scope.context, scope.up_to)
            .await
            .map_err(|error| error.to_string())?;
        let file = settings
            .read(&scope.target)
            .await
            .map_err(|error| error.to_string())?;
        let resolved = resolution.to_json();
        let (namespaces, tools) = self
            .availability_of(
                &composed.extensions,
                project_id,
                directory.as_deref(),
                &resolved,
            )
            .await?;
        let definitions = settings.definitions(project_id);
        let extensions: Vec<Value> = composed
            .extensions
            .iter()
            .map(|extension| {
                let one = &resolved["extensions"][&extension.id];
                let definition = definitions.iter().find(|d| d.id == extension.id);
                let upgraded = file
                    .entries
                    .get(&extension.id)
                    .zip(definition)
                    .map(|(stored, definition)| upgrade_entry(definition, stored));
                let stored = match &upgraded {
                    Some(EntryUpgrade::Current(entry)) => {
                        let entry = serde_json::to_value(entry).unwrap_or_default();
                        let mut out = Map::new();
                        if let Some(enabled) = entry["enabled"].as_bool() {
                            out.insert("enabled".into(), enabled.into());
                        }
                        let settings = entry["settings"].as_object().cloned().unwrap_or_default();
                        out.insert("settings".into(), settings.into());
                        Value::Object(out)
                    }
                    _ => Value::Null,
                };
                let locked = if scope.up_to == UpTo::Conversation {
                    ExtensionSettings::locked_fields(
                        scope.context.applied_profile.as_ref(),
                        &extension.id,
                    )
                } else {
                    Vec::new()
                };
                let pick = |names: Vec<&str>, states: &Map<String, Value>| {
                    let found = names
                        .into_iter()
                        .filter_map(|name| Some((name.to_owned(), states.get(name)?.clone())));
                    Value::Object(found.collect())
                };
                let mut view = json!({
                    "metadata": metadata(extension),
                    "settingsSchema": extension.settings,
                    "accountKinds": extension.accounts,
                    "enabled": one["enabled"],
                    "fields": one["fields"],
                    "stored": stored,
                    "readOnly": matches!(upgraded, Some(EntryUpgrade::Newer { .. })),
                    "locked": locked,
                    "availability": pick(
                        extension.namespaces.iter().map(|n| n.id.as_str()).collect(),
                        &namespaces,
                    ),
                    "toolAvailability": pick(
                        extension.tools.iter().map(|t| t.name.as_str()).collect(),
                        &tools,
                    ),
                });
                if !extension.uses.is_empty() {
                    view["uses"] = json!(extension.uses);
                }
                view
            })
            .collect();
        let diagnostics = resolved["diagnostics"].clone();
        let unknown: Vec<Value> = resolution
            .unknown
            .iter()
            .map(|entry| json!({ "id": entry.id, "layer": entry.layer.as_str() }))
            .collect();
        let catalog = self
            .catalog
            .entries(directory.as_deref())
            .await
            .map_err(|error| error.0)?;
        Ok(json!({
            "target": wire,
            "extensions": extensions,
            "file": {
                "status": file.status,
                "path": file.path,
                "revision": file.revision,
                "digest": file.digest,
                "trustState": file.trust_state,
            },
            "diagnostics": diagnostics,
            "catalog": catalog,
            "imageModels": self.image_models().await,
            "unknown": unknown,
        }))
    }

    async fn availability_of(
        &self,
        extensions: &[Arc<Extension>],
        project_id: Option<&str>,
        directory: Option<&Path>,
        resolution: &Value,
    ) -> Result<(Map<String, Value>, Map<String, Value>), String> {
        let ports = self
            .host
            .scope(project_id.unwrap_or_default(), resolution.clone())?;
        let mut ports = ports.ports;
        if project_id.is_none() {
            ports.store = None;
        }
        let registry = self.engine.registry(directory).await?;
        let silent: Progress = Arc::new(|_, _| false);
        let session = ExtensionSession::new(ports.clone(), self.engine.runtime.web.clone(), silent);
        let mut run_ports = RunPorts::default();
        run_ports.extension_host = Some(session.clone());
        let host = RunHost {
            cwd: directory.map_or_else(
                || std::env::current_dir().unwrap_or_default(),
                Path::to_path_buf,
            ),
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
        let shaped = |states: &std::collections::BTreeMap<String, Availability>| {
            states
                .iter()
                .map(|(name, state)| (name.clone(), availability(state)))
                .collect()
        };
        Ok((shaped(&derived.namespaces), shaped(&derived.tools)))
    }
}
