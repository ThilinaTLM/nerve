//! Layered resolution of agent settings. Port of
//! `contracts/src/domains/agent-configuration/resolver.ts`.

use indexmap::IndexMap;
use nerve_contracts::{ModelSelection, ThinkingLevel};
use serde_json::{Map, Value, json};

use super::settings::{SKILL_SOURCES, entries, put, requirement_overlaps};
use crate::schema::escape_pointer;

/// A profile's contributions as a conversation applied them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProfileLayers {
    pub name: String,
    pub recommendations: Value,
    pub requirements: Value,
}

/// Whether the model a `/model` pointer names, or another referenced id, still exists.
pub type ReferenceCheck<'a> = dyn Fn(&str, &Value) -> bool + 'a;
pub type Clamp<'a> = dyn Fn(&ModelSelection, ThinkingLevel) -> ThinkingLevel + 'a;

#[derive(Default)]
pub struct ResolveOptions<'a> {
    pub child: bool,
    /// Authored enabled defaults of the sub-agent definitions, in catalog order.
    pub subagent_defaults: Option<&'a IndexMap<String, bool>>,
    pub user: Option<&'a Value>,
    pub project: Option<&'a Value>,
    pub process: Option<&'a Value>,
    pub conversation: Option<&'a Value>,
    pub applied_profile: Option<&'a ProfileLayers>,
    pub frozen_defaults: Option<&'a Value>,
    pub launch: Option<&'a Value>,
    /// Per skill source; a missing source takes the names the layers mention.
    pub eligible_skills: Option<&'a IndexMap<String, Vec<String>>>,
    pub eligible_mcp_servers: Option<&'a [String]>,
    pub clamp_thinking: Option<&'a Clamp<'a>>,
    pub reference_available: Option<&'a ReferenceCheck<'a>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    pub source: &'static str,
    pub profile: Option<String>,
    pub adjusted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub pointer: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub settings: Value,
    pub provenance: IndexMap<String, Provenance>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Resolved {
    /// The `AgentResolution` wire shape.
    pub fn to_json(&self) -> Value {
        let provenance: Map<String, Value> = self
            .provenance
            .iter()
            .map(|(pointer, value)| {
                let mut out = Map::new();
                out.insert("source".into(), value.source.into());
                if let Some(profile) = &value.profile {
                    out.insert("profile".into(), profile.clone().into());
                }
                if value.adjusted {
                    out.insert("adjusted".into(), true.into());
                }
                (pointer.clone(), Value::Object(out))
            })
            .collect();
        let diagnostics: Vec<Value> = self
            .diagnostics
            .iter()
            .map(|issue| json!({"code": issue.code, "pointer": issue.pointer}))
            .collect();
        json!({"settings": self.settings, "provenance": provenance, "diagnostics": diagnostics})
    }

    pub fn has(&self, code: &str) -> bool {
        self.diagnostics.iter().any(|issue| issue.code == code)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ResolveError {
    #[error("Overlapping profile contributions")]
    Overlapping,
    #[error("Child-only creation inputs")]
    ChildOnly,
    #[error("An existing child's launch choices are already frozen")]
    Frozen,
    #[error("Unsupported child launch reasoning")]
    ChildReasoning,
}

/// The defaults below every document.
pub fn builtin_settings() -> Value {
    json!({
        "reasoningLevel": "off",
        "permissionRuleSetId": "autonomous",
        "compaction": {"auto": true, "profile": "balanced", "customTriggerPercent": 80, "triggerTokenLimit": null},
        "retry": {"enabled": true, "maxRetries": 3, "baseDelayMs": 2000},
        "cacheWarming": {"enabled": true, "mode": "streaming"},
        "toolOutputClearing": {"enabled": false, "mode": "balanced"},
        "tools": {
            "python_exec": {"enabled": true, "settings": {}},
            "web_search": {"enabled": true},
            "web_fetch": {"enabled": true},
            "quick_script": {"enabled": true},
            "bash": {"settings": {"autoPromotion": {"enabled": true, "afterMs": 120000}, "maxTimeoutMs": 900000}},
            "plan_present": {"enabled": false, "settings": {"approvalProfile": "coding"}},
            "subagents": {"enabled": false}
        },
        "skills": {
            "defaults": {"file": true, "nerve": false, "agentBrowser": false, "browserValet": false},
            "file": {}, "nerve": {}, "agentBrowser": {}, "browserValet": {}
        }
    })
}

/// Drops what a child cannot have from the settings below it.
pub fn project_child_settings(settings: &Value) -> Value {
    let mut copy = settings.clone();
    if let Some(object) = copy.as_object_mut() {
        object.shift_remove("subagents");
        if let Some(tools) = object.get_mut("tools").and_then(Value::as_object_mut) {
            tools.shift_remove("subagents");
            tools.shift_remove("plan_present");
        }
    }
    copy
}

fn named(value: &Value, key: &str) -> Option<bool> {
    value.as_object()?.get(key)?.as_bool()
}

/// Resolves the layers. Layer values are settings already validated against their role.
pub fn resolve(options: &ResolveOptions<'_>) -> Result<Resolved, ResolveError> {
    let profile = options.applied_profile;
    if let Some(profile) = profile
        && !requirement_overlaps(&profile.recommendations, &profile.requirements).is_empty()
    {
        return Err(ResolveError::Overlapping);
    }
    if !options.child && (options.frozen_defaults.is_some() || options.launch.is_some()) {
        return Err(ResolveError::ChildOnly);
    }
    if options.frozen_defaults.is_some() && options.launch.is_some() {
        return Err(ResolveError::Frozen);
    }
    let mut layers: Vec<(&'static str, Value)> = Vec::new();
    if let Some(frozen) = options.frozen_defaults {
        layers.push(("frozen", frozen.clone()));
    } else {
        let mut builtin = builtin_settings();
        let subagents: Map<String, Value> = options
            .subagent_defaults
            .into_iter()
            .flatten()
            .map(|(name, enabled)| (name.clone(), json!({"enabled": enabled})))
            .collect();
        builtin["subagents"] = Value::Object(subagents);
        let scoped = [
            ("builtin", Some(&builtin)),
            ("user", options.user),
            ("project", options.project),
            ("process", options.process),
        ];
        for (source, value) in scoped {
            if let Some(value) = value {
                let value = if options.child {
                    project_child_settings(value)
                } else {
                    value.clone()
                };
                layers.push((source, value));
            }
        }
        if let Some(profile) = profile {
            layers.push(("recommendation", profile.recommendations.clone()));
        }
    }
    if let Some(conversation) = options.conversation {
        layers.push(("conversation", conversation.clone()));
    }
    if let Some(launch) = options.launch {
        layers.push(("launch", launch.clone()));
    }
    if let Some(profile) = profile {
        layers.push(("requirement", profile.requirements.clone()));
    }
    let profile_of = |source: &str| {
        profile
            .filter(|_| source == "recommendation" || source == "requirement")
            .map(|profile| profile.name.clone())
    };
    let mut result = Resolved {
        settings: json!({
            "tools": {"python_exec": {"settings": {}}},
            "skills": {"file": {}, "nerve": {}, "agentBrowser": {}, "browserValet": {}}
        }),
        provenance: IndexMap::new(),
        diagnostics: Vec::new(),
    };
    let provide = |result: &mut Resolved, pointer: String, value: Value, source: &'static str| {
        put(&mut result.settings, &pointer, value);
        result.provenance.insert(
            pointer,
            Provenance {
                source,
                profile: profile_of(source),
                adjusted: false,
            },
        );
    };
    for (source, value) in &layers {
        for (pointer, field) in entries(value) {
            if !pointer.is_empty() {
                provide(&mut result, pointer, field, source);
            }
        }
    }
    // Named decisions and source defaults compete within each layer, not as object leaves.
    for kind in SKILL_SOURCES {
        let names: Vec<String> = if let Some(frozen) = options.frozen_defaults {
            frozen["skills"][kind]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(name, _)| name.clone())
                .collect()
        } else {
            let listed: Vec<String> = match options.eligible_skills.and_then(|map| map.get(kind)) {
                Some(eligible) => eligible.clone(),
                None => layers
                    .iter()
                    .filter_map(|(_, value)| value["skills"][kind].as_object())
                    .flat_map(|object| object.keys().cloned())
                    .collect(),
            };
            unique(listed)
        };
        if options.frozen_defaults.is_some() {
            result.settings["skills"][kind] = json!({});
        }
        for name in names {
            for (source, value) in layers.iter().rev() {
                let decision = named(&value["skills"][kind], &name)
                    .or_else(|| named(&value["skills"]["defaults"], kind));
                if let Some(decision) = decision {
                    let pointer = format!("/skills/{kind}/{}", escape_pointer(&name));
                    provide(&mut result, pointer, decision.into(), source);
                    break;
                }
            }
        }
    }
    // Per server name, the highest layer with a decision wins; a name no layer decides is
    // left out, so the entry's own `enabled` in mcp.json decides.
    result
        .provenance
        .retain(|pointer, _| !pointer.starts_with("/mcpServers/servers/"));
    if let Some(mcp) = result
        .settings
        .get_mut("mcpServers")
        .and_then(Value::as_object_mut)
    {
        mcp.shift_remove("servers");
    }
    let server_names: Vec<String> = unique(match options.eligible_mcp_servers {
        Some(names) => names.to_vec(),
        None => layers
            .iter()
            .filter_map(|(_, value)| value["mcpServers"]["servers"].as_object())
            .flat_map(|object| object.keys().cloned())
            .collect(),
    });
    for name in server_names {
        for (source, value) in layers.iter().rev() {
            let mcp = &value["mcpServers"];
            let decision = named(&mcp["servers"], &name).or_else(|| named(mcp, "defaults"));
            if let Some(decision) = decision {
                let pointer = format!("/mcpServers/servers/{}", escape_pointer(&name));
                provide(&mut result, pointer, decision.into(), source);
                break;
            }
        }
    }
    let model: Option<ModelSelection> =
        serde_json::from_value(result.settings["model"].clone()).ok();
    let level: Option<ThinkingLevel> =
        serde_json::from_value(result.settings["reasoningLevel"].clone()).ok();
    if model.is_none() {
        result.diagnostics.push(Diagnostic {
            code: "model-required",
            pointer: "/model".into(),
        });
    }
    if let (Some(model), Some(level), Some(clamp)) = (&model, level, options.clamp_thinking) {
        let adjusted = clamp(model, level);
        if adjusted != level {
            let source_of = |result: &Resolved, pointer: &str| {
                result.provenance.get(pointer).map(|value| value.source)
            };
            let reasoning_source = source_of(&result, "/reasoningLevel");
            let model_source = source_of(&result, "/model");
            // Fit mixed-layer choices, never a required level or an invalid authored pair.
            let code =
                if reasoning_source == Some("requirement") || reasoning_source == model_source {
                    "unsupported-reasoning"
                } else {
                    result.settings["reasoningLevel"] = adjusted.as_str().into();
                    if let Some(value) = result.provenance.get_mut("/reasoningLevel") {
                        value.adjusted = true;
                    }
                    "reasoning-adjusted"
                };
            result.diagnostics.push(Diagnostic {
                code,
                pointer: "/reasoningLevel".into(),
            });
        }
    }
    if let Some(available) = options.reference_available {
        for (pointer, value) in entries(&result.settings) {
            if [
                "/model",
                "/profileId",
                "/permissionRuleSetId",
                "/approvalProfile",
            ]
            .iter()
            .any(|suffix| pointer.ends_with(suffix))
                && !available(&pointer, &value)
            {
                result.diagnostics.push(Diagnostic {
                    code: "missing-reference",
                    pointer,
                });
            }
        }
    }
    Ok(result)
}

fn unique(names: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    names
        .into_iter()
        .filter(|name| seen.insert(name.clone()))
        .collect()
}

/// Captures a child's defaults below requirements; parent preferences are never copied.
pub fn freeze_child_preferences(options: &ResolveOptions<'_>) -> Result<Value, ResolveError> {
    let mut profile = options.applied_profile.cloned();
    if let Some(profile) = &mut profile {
        if !requirement_overlaps(&profile.recommendations, &profile.requirements).is_empty() {
            return Err(ResolveError::Overlapping);
        }
        profile.requirements = json!({});
    }
    let result = resolve(&ResolveOptions {
        child: true,
        frozen_defaults: None,
        conversation: None,
        applied_profile: profile.as_ref(),
        subagent_defaults: options.subagent_defaults,
        user: options.user,
        project: options.project,
        process: options.process,
        launch: options.launch,
        eligible_skills: options.eligible_skills,
        eligible_mcp_servers: options.eligible_mcp_servers,
        clamp_thinking: options.clamp_thinking,
        reference_available: options.reference_available,
    })?;
    if result.has("unsupported-reasoning") {
        return Err(ResolveError::ChildReasoning);
    }
    let mut frozen = result.settings;
    let keep = |value: &mut Value, names: &[String]| {
        if let Some(object) = value.as_object_mut() {
            object.retain(|name, _| names.iter().any(|other| other == name));
        }
    };
    for kind in SKILL_SOURCES {
        let eligible = options
            .eligible_skills
            .and_then(|map| map.get(kind))
            .map_or(&[][..], Vec::as_slice);
        keep(&mut frozen["skills"][kind], eligible);
    }
    if let Some(servers) = frozen.pointer_mut("/mcpServers/servers") {
        keep(servers, options.eligible_mcp_servers.unwrap_or_default());
    }
    Ok(frozen)
}
