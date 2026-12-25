//! Switching or reapplying the profile of a lead conversation: a preview the user confirms,
//! then one write of `agent.json`. An interrupted approval needs a new confirmation. Port of
//! `profile-transitions.ts`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use indexmap::IndexMap;
use serde_json::{Value, json};

use super::profiles::Lookup;
use super::resolve::Resolved;
use super::resources::Layers;
use super::service::{AgentService, Captured, Defaults, Effective, Layer};
use super::settings::{entries, equal};
use super::views::document_source;
use crate::error::{ConfigError, Result};
use crate::store::Expected;

/// What the user confirmed (`ProfileTransitionInput`).
#[derive(Debug, Clone)]
pub struct Transition {
    pub conversation_id: String,
    /// `targetProfile`: name and digest.
    pub target_name: String,
    pub target_digest: String,
    pub expected: Expected,
    /// An approved plan applies the profile; it then needs a usable model.
    pub plan_approval: bool,
    /// Keep the profile and take its current definition.
    pub reapply: bool,
    /// `model` and `reasoningLevel` chosen with the confirmation.
    pub choices: Value,
}

struct Prepared {
    current: Captured,
    defaults: Defaults,
    source: Layer,
    applied: Value,
    preview: Value,
}

enum Capture {
    Ready(Box<Prepared>),
    /// The result to return as it is.
    Failed(Value),
}

#[derive(Clone)]
pub struct ProfileTransitions {
    service: AgentService,
    /// One apply at a time per conversation.
    serial: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
}

fn refresh_required(reason: &str, diagnostics: Vec<Value>) -> Value {
    json!({"status": "refresh_required", "reason": reason, "diagnostics": diagnostics})
}

impl ProfileTransitions {
    pub fn new(service: AgentService) -> Self {
        Self {
            service,
            serial: Arc::default(),
        }
    }

    fn diagnostics(&self, id: &str, code: &str) -> Vec<Value> {
        let path = self
            .service
            .files()
            .paths
            .conversation_config_dir(id)
            .map(|dir| dir.join("agent.json").to_string_lossy().into_owned())
            .unwrap_or_default();
        vec![json!({
            "scope": "conversation",
            "scopeId": id,
            "document": "agent",
            "path": path,
            "code": code,
            "pointer": "/appliedProfile",
            "affectedCapability": "profile-transition",
            "recoveryChoices": ["retry", "reload"],
        })]
    }

    fn unavailable(&self, id: &str) -> Value {
        let mut diagnostics: Vec<Value> = self
            .service
            .health()
            .into_iter()
            .filter(|issue| issue["scopeId"] == id)
            .collect();
        if diagnostics.is_empty() {
            diagnostics = self.diagnostics(id, "configuration-unavailable");
        }
        json!({"status": "unavailable", "diagnostics": diagnostics})
    }

    async fn capture(&self, id: &str, name: &str) -> Result<Capture> {
        let current = self.service.capture_effective(id).await?;
        let Effective::Available {
            child,
            resolution: prior,
            sources,
            ..
        } = &current.view
        else {
            return Ok(Capture::Failed(self.unavailable(id)));
        };
        if *child {
            return Ok(Capture::Failed(refresh_required(
                "requirement_conflict",
                self.diagnostics(id, "child-profile-switch-unsupported"),
            )));
        }
        let Some(source) = sources
            .iter()
            .find(|layer| layer.target.name() == "conversation")
            .filter(|layer| layer.document.get("appliedProfile").is_some())
        else {
            return Ok(Capture::Failed(self.unavailable(id)));
        };
        let target = self.service.target(id).await?;
        let project = match &target {
            super::documents::Target::Conversation { project_id, .. } => project_id.clone(),
            _ => return Err(ConfigError::Unavailable),
        };
        let defaults = self.service.capture_defaults(&project).await?;
        let lookup = self.service.lead_profile(name, &project).await?;
        let (origin, digest, definition) = match lookup {
            Lookup::Available {
                source,
                digest,
                definition,
            } => (source, digest, definition),
            Lookup::Unavailable { diagnostics } => {
                let untrusted = diagnostics.iter().any(|issue| {
                    matches!(issue["code"].as_str(), Some("needs-review" | "declined"))
                });
                let reason = if untrusted {
                    "target_untrusted"
                } else {
                    "target_unavailable"
                };
                return Ok(Capture::Failed(refresh_required(reason, diagnostics)));
            }
        };
        let mut applied = json!({
            "name": name,
            "source": origin,
            "sourceDigest": digest,
            "instructions": definition["instructions"],
            "recommendations": definition.get("recommendations").cloned().unwrap_or(json!({})),
            "requirements": definition.get("requirements").cloned().unwrap_or(json!({})),
        });
        if let Some(extensions) = definition.get("extensions") {
            applied["extensions"] = extensions.clone();
        }
        let source = source.clone();
        let next = resolve(&defaults, &source.document["overrides"], &applied)?;
        let preview = preview_of(prior, &next, &source, &applied, definition)?;
        Ok(Capture::Ready(Box::new(Prepared {
            current,
            defaults,
            source,
            applied,
            preview,
        })))
    }

    /// `PreviewProfileTransitionResult`.
    pub async fn preview(&self, id: &str, name: &str) -> Value {
        for _ in 0..3 {
            match self.capture(id, name).await {
                Err(_) => return self.unavailable(id),
                Ok(Capture::Failed(result)) => return result,
                Ok(Capture::Ready(prepared)) => {
                    if prepared.current.fence.is_current() && prepared.defaults.fence.is_current() {
                        return json!({"status": "ready", "preview": prepared.preview});
                    }
                }
            }
        }
        refresh_required(
            "configuration_changed",
            self.diagnostics(id, "dependencies-changing"),
        )
    }

    /// A refusal that carries what the user would confirm now.
    async fn refresh(&self, input: &Transition, reason: &str) -> Value {
        let latest = self
            .preview(&input.conversation_id, &input.target_name)
            .await;
        if latest["status"] != "ready" {
            return latest;
        }
        let mut result = refresh_required(reason, Vec::new());
        result["preview"] = latest["preview"].clone();
        result
    }

    /// `ProfileTransitionResult`.
    pub async fn apply(&self, input: &Transition) -> Result<Value> {
        check_choices(&input.choices)?;
        let id = input.conversation_id.clone();
        let lock = self
            .serial
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(id.clone())
            .or_default()
            .clone();
        let result = {
            let _guard = lock.lock().await;
            self.apply_locked(input).await
        };
        let mut serial = self.serial.lock().unwrap_or_else(PoisonError::into_inner);
        // The map and this call hold the only references when nobody waits.
        if Arc::strong_count(&lock) == 2 {
            serial.remove(&id);
        }
        result
    }

    async fn apply_locked(&self, input: &Transition) -> Result<Value> {
        let id = &input.conversation_id;
        match self.commit(input).await {
            Ok(result) => Ok(result),
            Err(error) => {
                let target = self.service.target(id).await?;
                if self
                    .service
                    .ensure_loaded(&target)
                    .await?
                    .loaded()
                    .is_none()
                {
                    Ok(self.unavailable(id))
                } else if matches!(error, ConfigError::Conflict) {
                    Ok(self.refresh(input, "configuration_changed").await)
                } else {
                    Err(error)
                }
            }
        }
    }

    async fn commit(&self, input: &Transition) -> Result<Value> {
        let id = &input.conversation_id;
        let prepared = match self.capture(id, &input.target_name).await? {
            Capture::Failed(result) => return Ok(result),
            Capture::Ready(prepared) => prepared,
        };
        let Prepared {
            current,
            defaults,
            source,
            applied,
            ..
        } = *prepared;
        let mut failure = None;
        if applied["sourceDigest"] != input.target_digest.as_str() {
            failure = Some("target_changed");
        } else if source.revision != input.expected.revision
            || source.digest != input.expected.digest
            || (input.reapply
                && source.document["appliedProfile"]["name"] != input.target_name.as_str())
        {
            failure = Some("configuration_changed");
        }
        let mut overrides = source.document["overrides"].clone();
        if let Some(choices) = input.choices.as_object() {
            for (key, value) in choices {
                let required = applied["requirements"].get(key);
                if required.is_some_and(|required| !equal(required, value)) {
                    failure = Some("requirement_conflict");
                }
                overrides[key.as_str()] = value.clone();
            }
        }
        let resolution = resolve(&defaults, &overrides, &applied)?;
        let unusable = resolution.diagnostics.iter().any(|issue| {
            issue.code == "unsupported-reasoning"
                || (input.plan_approval
                    && (issue.code == "model-required"
                        || (issue.code == "missing-reference" && issue.pointer == "/model")))
        });
        if unusable {
            failure = Some("requirement_conflict");
        }
        let mut fence = current.fence;
        fence.include(&defaults.fence);
        if !fence.is_current() {
            failure = Some("configuration_changed");
        }
        if let Some(reason) = failure {
            return Ok(self.refresh(input, reason).await);
        }
        let saved = self
            .service
            .commit_profile(
                id,
                input.expected.clone(),
                applied,
                input.choices.clone(),
                defaults.fence,
            )
            .await?;
        let mut committed = source;
        committed.generation = saved.value.generation;
        committed.revision = saved.value.revision;
        committed.digest = saved.value.digest.clone();
        Ok(json!({
            "status": "applied",
            "source": document_source(&committed),
            "effective": self.service.effective_view(id).await?,
        }))
    }
}

fn check_choices(choices: &Value) -> Result<()> {
    let invalid = || ConfigError::msg("Invalid implementation choices");
    if choices.is_null() {
        return Ok(());
    }
    let fields = choices.as_object().ok_or_else(invalid)?;
    if fields
        .keys()
        .any(|key| key != "model" && key != "reasoningLevel")
    {
        return Err(invalid());
    }
    Ok(())
}

fn resolve(defaults: &Defaults, overrides: &Value, applied: &Value) -> Result<Resolved> {
    Ok(defaults.snapshot.resolve(Layers {
        user: Some(&defaults.user),
        project: Some(&defaults.project),
        conversation: Some(overrides),
        applied_profile: Some(applied),
        ..Layers::default()
    })?)
}

fn preview_of(
    prior: &Resolved,
    next: &Resolved,
    source: &Layer,
    applied: &Value,
    definition: Value,
) -> Result<Value> {
    let previous: IndexMap<String, Value> = entries(&prior.settings).into_iter().collect();
    let following: IndexMap<String, Value> = entries(&next.settings).into_iter().collect();
    let prior_sources = prior.to_json()["provenance"].clone();
    let resolution = next.to_json();
    let sources = &resolution["provenance"];
    let same = |left: Option<&Value>, right: Option<&Value>| match (left, right) {
        (Some(left), Some(right)) => equal(left, right),
        (None, None) => true,
        _ => false,
    };
    let mut pointers: Vec<&String> = previous.keys().collect();
    pointers.extend(following.keys().filter(|key| !previous.contains_key(*key)));
    let mut changed = Vec::new();
    for pointer in pointers {
        let (before, after) = (previous.get(pointer), following.get(pointer));
        let before_source = prior_sources.get(pointer);
        let after_source = sources.get(pointer);
        if same(before, after) && same(before_source, after_source) {
            continue;
        }
        let mut field = json!({"pointer": pointer, "before": before, "after": after});
        if let Some(source) = before_source {
            field["beforeSource"] = source.clone();
        }
        if let Some(source) = after_source {
            field["afterSource"] = source.clone();
        }
        changed.push(field);
    }
    let old = source.document["appliedProfile"].get("instructions");
    if !same(old, applied.get("instructions")) {
        changed.push(json!({
            "pointer": "/appliedProfile/instructions",
            "before": old,
            "after": applied["instructions"],
        }));
    }
    let unchanged: Vec<Value> = entries(&applied["requirements"])
        .into_iter()
        .filter(|(pointer, value)| {
            same(previous.get(pointer), Some(value))
                && same(prior_sources.get(pointer), sources.get(pointer))
        })
        .map(|(pointer, value)| json!({"pointer": pointer, "value": value}))
        .collect();
    Ok(json!({
        "targetDefinition": definition,
        "changedFields": changed,
        "unchangedRequirements": unchanged,
        "targetProfile": {"name": applied["name"], "digest": applied["sourceDigest"]},
        "source": applied["source"],
        "expectedRevision": source.revision,
        "expectedDigest": source.digest,
        "recommendations": applied["recommendations"],
        "requirements": applied["requirements"],
        "resolution": resolution,
    }))
}

#[cfg(test)]
#[path = "tests/transitions.rs"]
mod tests;
