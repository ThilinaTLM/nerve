//! What a new conversation starts from: the profile a lead or a sub-agent is created with,
//! and the documents written for it. Port of `scoped-conversation-creation.ts` and the
//! fork copy of `scoped-agent-configuration.ts`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use serde_json::{Map, Value, json};

use super::documents::Target;
use super::normalize::normalize_overrides;
use super::profiles::Lookup;
use super::resolve::Resolved;
use super::resources::Layers;
use super::service::{AgentService, Effective};
use super::settings::lead_settings;
use crate::error::{ConfigError, Result};
use crate::extensions::{Context, ExtensionSettings, UpTo};
use crate::fence::Fence;

/// Refuses a child whose permission rule set cannot be used.
#[async_trait]
pub trait ChildPermission: Send + Sync {
    async fn validate(&self, rule_set_id: &str) -> Result<()>;
}

/// What `conversation.create` or a sub-agent launch asks for.
#[derive(Debug, Clone, Default)]
pub struct CreationRequest {
    pub project_id: String,
    pub parent_id: Option<String>,
    /// The name and digest of the profile the user picked.
    pub agent_profile: Option<(String, String)>,
    /// `LeadSettingsOverrides`, or null.
    pub overrides: Value,
    pub instructions: Option<String>,
    pub system_prompt: Option<String>,
    pub working_directory: Option<String>,
    /// What [`Creation::resolve_profile`] returned for a child.
    pub application: Option<Value>,
}

/// What a creation would start from.
pub struct Resolution {
    /// The `appliedProfile` snapshot.
    pub applied: Value,
    pub resolved: Resolved,
    pub(crate) frozen: Option<Value>,
    pub fence: Fence,
}

/// The model of a resolution that can be run.
pub fn require_ready(resolution: &Resolved) -> Result<Value> {
    let errors: Vec<String> = resolution
        .diagnostics
        .iter()
        .filter(|issue| {
            issue.code == "model-required"
                || issue.code == "unsupported-reasoning"
                || (issue.code == "missing-reference" && issue.pointer == "/model")
        })
        .map(|issue| format!("{} {}", issue.code, issue.pointer))
        .collect();
    if !errors.is_empty() {
        return Err(ConfigError::msg(format!(
            "Agent configuration is not ready: {}",
            errors.join(", ")
        )));
    }
    let model = resolution.settings.get("model").filter(|m| !m.is_null());
    model
        .cloned()
        .ok_or_else(|| ConfigError::msg("Agent configuration requires a model"))
}

fn applied_profile(name: &str, origin: &str, digest: &str, definition: &Value) -> Value {
    let part = |key: &str| definition.get(key).cloned().unwrap_or(json!({}));
    let mut applied = json!({
        "name": name,
        "source": origin,
        "sourceDigest": digest,
        "instructions": definition["instructions"],
        "recommendations": part("recommendations"),
        "requirements": part("requirements"),
    });
    if let Some(extensions) = definition.get("extensions") {
        applied["extensions"] = extensions.clone();
    }
    applied
}

fn delegation_refused() -> ConfigError {
    ConfigError::msg("Children cannot delegate")
}

#[derive(Clone)]
pub struct Creation {
    service: AgentService,
    extensions: Option<ExtensionSettings>,
    permission: Arc<dyn ChildPermission>,
    /// Launch selections handed out: token to parent and profile. Only these may create
    /// a child.
    launches: Arc<Mutex<HashMap<String, (String, String)>>>,
}

impl Creation {
    pub fn new(
        service: AgentService,
        extensions: Option<ExtensionSettings>,
        permission: Arc<dyn ChildPermission>,
    ) -> Self {
        Self {
            service,
            extensions,
            permission,
            launches: Arc::default(),
        }
    }

    /// The parent's settings, when it may delegate.
    async fn parent(&self, parent_id: &str) -> Result<(Value, String, Fence)> {
        let capture = self.service.capture_effective(parent_id).await?;
        let Effective::Available {
            child: false,
            resolution,
            ..
        } = capture.view
        else {
            return Err(delegation_refused());
        };
        match self.service.target(parent_id).await? {
            Target::Conversation { project_id, .. } => {
                Ok((resolution.settings, project_id, capture.fence))
            }
            _ => Err(delegation_refused()),
        }
    }

    /// The choices the parent's settings give a sub-agent profile, and their fence.
    async fn launch(&self, parent_id: &str, name: &str) -> Result<(Value, Fence)> {
        let (settings, _, fence) = self.parent(parent_id).await?;
        let selected = settings["subagents"].get(name).and_then(Value::as_object);
        let enabled = settings["tools"]["subagents"]["enabled"] == true;
        match selected {
            Some(selected) if enabled && selected.get("enabled") != Some(&false.into()) => {
                let mut choices = selected.clone();
                choices.shift_remove("enabled");
                Ok((Value::Object(choices), fence))
            }
            _ => Err(ConfigError::msg(format!(
                "Sub-agent profile disabled: {name}"
            ))),
        }
    }

    async fn resolve(
        &self,
        project_id: &str,
        name: &str,
        parent_id: Option<&str>,
        choices: Option<&Value>,
        target_digest: Option<&str>,
        preview: bool,
    ) -> Result<Resolution> {
        let child = parent_id.is_some();
        loop {
            let defaults = self.service.capture_defaults(project_id).await?;
            let profiles = self.service.profiles();
            let lookup = profiles.get(name, Some(project_id), child).await?;
            let Lookup::Available {
                source,
                digest,
                definition,
            } = lookup
            else {
                return Err(ConfigError::msg(format!("Profile unavailable: {name}")));
            };
            if target_digest.is_some_and(|target| target != digest) {
                return Err(ConfigError::msg(
                    "Selected creation profile changed; refresh selection",
                ));
            }
            let applied = applied_profile(name, source, &digest, &definition);
            let launch = match parent_id {
                Some(parent) => Some(self.launch(parent, name).await?),
                None => None,
            };
            let mut layers = Layers {
                child,
                user: Some(&defaults.user),
                project: Some(&defaults.project),
                applied_profile: Some(&applied),
                launch: launch.as_ref().map(|(choices, _)| choices),
                ..Layers::default()
            };
            let conversation = match choices {
                Some(choices) => {
                    let inherited = defaults.snapshot.inherited(layers)?;
                    Some(normalize_overrides(choices, &inherited)?)
                }
                None => None,
            };
            layers.conversation = conversation.as_ref();
            let resolved = defaults.snapshot.resolve(layers)?;
            // A preview shows a configuration that cannot run yet, with its diagnostics.
            if !preview {
                require_ready(&resolved)?;
            }
            let frozen = if child {
                let rules = resolved.settings["permissionRuleSetId"]
                    .as_str()
                    .unwrap_or_default();
                self.permission.validate(rules).await?;
                Some(defaults.snapshot.freeze_child(layers)?)
            } else {
                None
            };
            let mut fence = defaults.fence.clone();
            if let Some((_, parent)) = &launch {
                fence.include(parent);
            }
            if !fence.is_current() {
                continue;
            }
            return Ok(Resolution {
                applied,
                resolved,
                frozen,
                fence,
            });
        }
    }

    /// `ProjectAgentDefaultsResult`: the configuration a lead of the project would get,
    /// with an optional draft of choices. Port of `project-agent-defaults.ts`.
    pub async fn resolve_project(
        &self,
        project_id: &str,
        agent_profile: Option<(&str, &str)>,
        overrides: &Value,
    ) -> Result<Value> {
        let unavailable = |mut diagnostic: Value| {
            diagnostic["affectedCapability"] = "agent-configuration".into();
            diagnostic["recoveryChoices"] = json!(["retry"]);
            json!({"status": "unavailable", "diagnostics": [diagnostic]})
        };
        let about = |document: &str, path: &str, code: &str| {
            unavailable(json!({"scope": "project", "scopeId": project_id,
                "document": document, "path": path, "code": code, "pointer": ""}))
        };
        let failed = |error: ConfigError| {
            if error != ConfigError::Unavailable {
                return Err(error);
            }
            let health: Vec<Value> = self
                .service
                .health()
                .into_iter()
                .filter(|issue| {
                    issue["scope"] == "user"
                        || (issue["scope"] == "project" && issue["scopeId"] == project_id)
                })
                .collect();
            Ok(if health.is_empty() {
                about("agent", "config/agent.json", "dependencies-changing")
            } else {
                json!({"status": "unavailable", "diagnostics": health})
            })
        };
        for _ in 0..3 {
            let defaults = match self.service.capture_defaults(project_id).await {
                Ok(defaults) => defaults,
                Err(error) => return failed(error),
            };
            let captured = self.service.capture_creation_preferences(project_id).await;
            let (creation, creation_fence) = match captured {
                Ok(captured) => captured,
                Err(error) => return failed(error),
            };
            if creation["status"] == "unavailable" {
                return Ok(creation);
            }
            let name = match agent_profile {
                Some((name, _)) => name,
                None => creation["overrides"]["defaultAgentProfile"]
                    .as_str()
                    .unwrap_or_default(),
            };
            let profiles = self.service.profiles();
            let (source, digest, definition) =
                match profiles.get(name, Some(project_id), false).await? {
                    Lookup::Available {
                        source,
                        digest,
                        definition,
                    } => (source, digest, definition),
                    Lookup::Unavailable { diagnostics } => {
                        return Ok(json!({"status": "unavailable", "diagnostics": diagnostics}));
                    }
                };
            if agent_profile.is_some_and(|(_, target)| target != digest) {
                return Ok(about("profile", "agent-profiles", "target-changed"));
            }
            if !defaults.fence.is_current() || !creation_fence.is_current() {
                continue;
            }
            let applied = applied_profile(name, source, &digest, &definition);
            let mut layers = Layers {
                user: Some(&defaults.user),
                project: Some(&defaults.project),
                applied_profile: Some(&applied),
                ..Layers::default()
            };
            let inherited = defaults.snapshot.inherited(layers)?;
            let choices = match overrides {
                Value::Null => json!({}),
                choices => choices.clone(),
            };
            let conversation = normalize_overrides(&choices, &inherited)?;
            layers.conversation = Some(&conversation);
            let resolved = defaults.snapshot.resolve(layers)?;
            return Ok(json!({
                "status": "available",
                "appliedProfile": applied,
                "inherited": inherited,
                "resolution": resolved.to_json(),
                "diagnostics": creation["diagnostics"],
            }));
        }
        Err(ConfigError::msg(
            "Project configuration changed during resolution. Retry.",
        ))
    }

    /// The sub-agent profiles the parent can launch now.
    pub async fn usable_profiles(&self, parent_id: &str) -> Result<Vec<String>> {
        let (settings, project_id, _) = self.parent(parent_id).await?;
        let mut usable = Vec::new();
        let names = settings["subagents"]
            .as_object()
            .into_iter()
            .flat_map(Map::keys);
        for name in names {
            // One unavailable candidate does not hide the usable ones.
            let resolved = self.resolve(&project_id, name, Some(parent_id), None, None, false);
            if resolved.await.is_ok() {
                usable.push(name.clone());
            }
        }
        Ok(usable)
    }

    /// The launch selection of a sub-agent: `{config, launch}`.
    pub async fn resolve_profile(&self, parent_id: &str, profile: &str) -> Result<Value> {
        let (_, project_id, _) = self.parent(parent_id).await?;
        let profiles = self.service.profiles();
        let lookup = profiles.get(profile, Some(&project_id), true).await?;
        if let Lookup::Unavailable { diagnostics } = &lookup {
            let waiting = diagnostics
                .iter()
                .find_map(|item| match item["code"].as_str() {
                    Some("declined") => Some(format!(
                        "Profile \"{profile}\" is unavailable: the user declined it. Do not retry; choose another profile or tell the user."
                    )),
                    Some("needs-review") => Some(format!(
                        "Profile \"{profile}\" is unavailable: it waits for the user's review in Settings → Sub-agents and cannot be used until they approve it. Do not retry; choose another profile or tell the user."
                    )),
                    _ => None,
                });
            if let Some(message) = waiting {
                return Err(ConfigError::msg(message));
            }
        }
        let resolution = self
            .resolve(&project_id, profile, Some(parent_id), None, None, false)
            .await?;
        let settings = &resolution.resolved.settings;
        let token = crate::ids::create_id("launch");
        self.launches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(token.clone(), (parent_id.to_owned(), profile.to_owned()));
        Ok(json!({
            "config": {
                "agentProfile": profile,
                "model": settings["model"],
                "reasoningLevel": settings["reasoningLevel"],
                "permissionRuleSetId": settings["permissionRuleSetId"],
            },
            "launch": token,
        }))
    }

    async fn resolve_request(
        &self,
        request: &CreationRequest,
        preview: bool,
    ) -> Result<Resolution> {
        if let Some(parent) = &request.parent_id {
            let token = request
                .application
                .as_ref()
                .and_then(|application| application["launch"].as_str());
            let selection = token.and_then(|token| {
                self.launches
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(token)
                    .cloned()
            });
            let Some((_, profile)) = selection.filter(|(owner, _)| owner == parent) else {
                return Err(ConfigError::msg(
                    "Child creation requires a trusted launch selection",
                ));
            };
            return self
                .resolve(
                    &request.project_id,
                    &profile,
                    Some(parent),
                    None,
                    None,
                    preview,
                )
                .await;
        }
        let creation = self
            .service
            .creation_preferences(Some(&request.project_id))
            .await?;
        if creation["status"] == "unavailable" {
            return Err(ConfigError::msg("Creation preferences unavailable"));
        }
        let (name, digest) = match &request.agent_profile {
            Some((name, digest)) => (name.as_str(), Some(digest.as_str())),
            None => (
                creation["overrides"]["defaultAgentProfile"]
                    .as_str()
                    .unwrap_or_default(),
                None,
            ),
        };
        let choices = overrides_of(request)?;
        self.resolve(
            &request.project_id,
            name,
            None,
            Some(&choices),
            digest,
            preview,
        )
        .await
    }

    /// The configuration of a lead that is not created yet, for previews.
    pub async fn draft(
        &self,
        project_id: &str,
        agent_profile: Option<(&str, &str)>,
        overrides: &Value,
    ) -> Result<Resolution> {
        let request = CreationRequest {
            project_id: project_id.to_owned(),
            agent_profile: agent_profile.map(|(name, digest)| (name.into(), digest.into())),
            overrides: overrides.clone(),
            ..CreationRequest::default()
        };
        self.resolve_request(&request, true).await
    }

    /// Writes the documents of a new conversation. Repeating it changes nothing.
    pub async fn initialize(&self, id: &str, request: &CreationRequest) -> Result<()> {
        let paths = &self.service.files().paths;
        let document = paths.conversation_config_dir(id)?.join("agent.json");
        if tokio::fs::try_exists(&document).await? {
            return Ok(());
        }
        let child = request.parent_id.is_some();
        let resolution = self.resolve_request(request, false).await?;
        // A sub-agent's extension settings are frozen like its tool settings: user,
        // project and child profile at creation, never the parent's layer.
        if let (true, Some(extensions)) = (child, &self.extensions) {
            let context = Context {
                project_id: Some(request.project_id.clone()),
                applied_profile: Some(resolution.applied.clone()),
                ..Context::default()
            };
            let settings = extensions.resolve(&context, UpTo::Conversation).await?;
            let entries = extensions.freeze_entries(&settings, Some(&request.project_id));
            let target = Target::Conversation {
                id: id.to_owned(),
                project_id: request.project_id.clone(),
                child: true,
            };
            extensions.freeze_for_child(&target, entries).await?;
        }
        let overrides = if child {
            json!({})
        } else {
            overrides_of(request)?
        };
        let mut stored = json!({
            "schemaVersion": 1,
            "revision": 1,
            "overrides": overrides,
            "appliedProfile": resolution.applied,
        });
        let mut context = Map::new();
        if let Some(instructions) = &request.instructions {
            context.insert("instructions".into(), instructions.clone().into());
        }
        if let Some(prompt) = &request.system_prompt {
            context.insert("systemPrompt".into(), prompt.clone().into());
        }
        if !context.is_empty() {
            stored["context"] = context.into();
        }
        if let Some(frozen) = resolution.frozen {
            stored["frozenDefaults"] = frozen;
        }
        self.service
            .create_conversation(id, &stored, resolution.fence)
            .await?;
        Ok(())
    }

    /// The configuration a new conversation would start from.
    pub async fn prepare(&self, request: &CreationRequest) -> Result<Value> {
        let resolution = self.resolve_request(request, false).await?;
        let settings = &resolution.resolved.settings;
        let directory = match &request.working_directory {
            Some(directory) => directory.clone(),
            None => {
                let project = self.service.files().project(&request.project_id)?;
                project.directory.to_string_lossy().into_owned()
            }
        };
        Ok(json!({
            "model": settings["model"],
            "reasoningLevel": settings["reasoningLevel"],
            "permissionRuleSetId": settings["permissionRuleSetId"],
            "agentProfile": resolution.applied["name"],
            "systemPrompt": request.system_prompt,
            "instructions": request.instructions,
            "workingDirectory": directory,
        }))
    }

    /// The settings and profile name a new lead of a project would get.
    pub async fn defaults(&self, project_id: &str) -> Result<(Value, String)> {
        let creation = self.service.creation_preferences(Some(project_id)).await?;
        if creation["status"] != "available" {
            return Err(ConfigError::msg("Creation preferences unavailable"));
        }
        let name = creation["overrides"]["defaultAgentProfile"]
            .as_str()
            .unwrap_or_default();
        let resolution = self
            .resolve(project_id, name, None, None, None, false)
            .await?;
        Ok((resolution.resolved.settings, name.to_owned()))
    }

    /// Gives a fork the source's documents, byte for byte, before its row exists.
    pub async fn copy_documents(&self, source_id: &str, fork_id: &str) -> Result<()> {
        let paths = &self.service.files().paths;
        let from = paths.conversation_config_dir(source_id)?;
        let to = paths.conversation_config_dir(fork_id)?;
        let mut builder = tokio::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        builder.mode(0o700);
        builder.create(&to).await?;
        for name in [
            "agent.json",
            "permissions.json",
            "capabilities.json",
            "extensions.json",
        ] {
            let target = to.join(name);
            if tokio::fs::try_exists(&target).await? {
                return Err(ConfigError::msg(format!("{name} already exists")));
            }
            match tokio::fs::copy(from.join(name), target).await {
                Ok(_) => {}
                // Only the agent document is mandatory.
                Err(error)
                    if error.kind() == std::io::ErrorKind::NotFound && name != "agent.json" => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}

fn overrides_of(request: &CreationRequest) -> Result<Value> {
    if request.overrides.is_null() {
        return Ok(json!({}));
    }
    Ok(lead_settings(&request.overrides)?)
}

#[cfg(test)]
#[path = "tests/creation.rs"]
mod tests;
