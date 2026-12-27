//! Keeping documents sparse. Port of
//! `contracts/src/domains/agent-configuration/normalization.ts`.

use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use super::resolve::{ProfileLayers, ResolveError, ResolveOptions, resolve};
use super::settings::{SKILL_SOURCES, entries, equal, lead_settings, put};
use crate::schema::{Issues, escape_pointer};

/// Resolution below a conversation: recommendations, never requirements or choices.
pub fn inherited_conversation_settings(options: ResolveOptions<'_>) -> Result<Value, ResolveError> {
    let profile = options.applied_profile.map(|profile| ProfileLayers {
        requirements: json!({}),
        ..profile.clone()
    });
    Ok(resolve(&ResolveOptions {
        conversation: None,
        launch: None,
        applied_profile: profile.as_ref(),
        ..options
    })?
    .settings)
}

type Named = IndexMap<String, bool>;

fn named(value: &Value) -> Named {
    value
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| Some((name.clone(), value.as_bool()?)))
        .collect()
}

/// A default and its named exceptions, against the layer below.
struct Group<'a> {
    named: Named,
    inherited: Named,
    local_default: Option<bool>,
    inherited_default: Option<bool>,
    default_pointer: &'a str,
    named_prefix: &'a str,
}

impl Group<'_> {
    fn write(&self, result: &mut Value) {
        // An equal default can still mask lower-layer named exceptions.
        let keep = self.local_default.filter(|local| {
            Some(*local) != self.inherited_default
                || self
                    .inherited
                    .iter()
                    .any(|(name, value)| !self.named.contains_key(name) && value != local)
        });
        if let Some(local) = keep {
            put(result, self.default_pointer, local.into());
        }
        for (name, value) in &self.named {
            let baseline = keep
                .or_else(|| self.inherited.get(name).copied())
                .or(self.inherited_default);
            if Some(*value) != baseline {
                let pointer = format!("{}/{}", self.named_prefix, escape_pointer(name));
                put(result, &pointer, (*value).into());
            }
        }
    }
}

/// Keeps only the overrides that differ from the resolved layer below.
pub fn normalize_overrides(overrides: &Value, inherited: &Value) -> Result<Value, Issues> {
    let current = lead_settings(overrides)?;
    let lower = lead_settings(inherited)?;
    let below: IndexMap<String, Value> = entries(&lower).into_iter().collect();
    let mut result = Value::Object(Map::new());
    for (pointer, value) in entries(&current) {
        if pointer.is_empty()
            || pointer.starts_with("/skills/")
            || pointer.starts_with("/mcpServers/")
        {
            continue;
        }
        if !below
            .get(&pointer)
            .is_some_and(|other| equal(&value, other))
        {
            put(&mut result, &pointer, value);
        }
    }
    for source in SKILL_SOURCES {
        Group {
            named: named(&current["skills"][source]),
            inherited: named(&lower["skills"][source]),
            local_default: current["skills"]["defaults"][source].as_bool(),
            inherited_default: lower["skills"]["defaults"][source].as_bool(),
            default_pointer: &format!("/skills/defaults/{source}"),
            named_prefix: &format!("/skills/{source}"),
        }
        .write(&mut result);
    }
    Group {
        named: named(&current["mcpServers"]["servers"]),
        inherited: named(&lower["mcpServers"]["servers"]),
        local_default: current["mcpServers"]["defaults"].as_bool(),
        inherited_default: lower["mcpServers"]["defaults"].as_bool(),
        default_pointer: "/mcpServers/defaults",
        named_prefix: "/mcpServers/servers",
    }
    .write(&mut result);
    lead_settings(&result)
}

/// Creation preferences: model sets ignore order and duplicates; only differences are kept.
pub fn normalize_creation_overrides(overrides: &Value, inherited: &Value) -> Value {
    let mut result = Map::new();
    let profile = &overrides["defaultAgentProfile"];
    if !profile.is_null() && profile != &inherited["defaultAgentProfile"] {
        result.insert("defaultAgentProfile".into(), profile.clone());
    }
    if let Some(models) = overrides["scopedModels"].as_array() {
        let same = inherited["scopedModels"].as_array().is_some_and(|lower| {
            models.iter().all(|m| lower.iter().any(|o| equal(m, o)))
                && lower.iter().all(|m| models.iter().any(|o| equal(m, o)))
        });
        if !same {
            result.insert("scopedModels".into(), overrides["scopedModels"].clone());
        }
    }
    Value::Object(result)
}
