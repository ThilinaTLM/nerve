//! Same-file version steps of project documents. Plain JSON only: these shapes are frozen and
//! must not follow later changes to the contracts. Area 03's migrator keeps its own copy of the
//! rule conversions for home files; both must give the same results.

pub mod rules;

use serde_json::{Map, Value, json};

/// Removed tools: the whole entry goes.
const REMOVED: [&str; 5] = [
    "jira",
    "confluence",
    "generate_image",
    "kroki_export",
    "explain_image",
];
/// Tool keys that moved into extension settings.
const MOVED: [(&str, &str); 2] = [("web_search", "profileId"), ("quick_script", "settings")];

pub const MOVED_KEYS_NOTICE: &str = "Settings for Jira, Confluence, Image generation, Image explanation, Diagram export and Web search moved to Extensions (Jira, Confluence, diagrams and images are now reached through quick_script); they were removed from this file. Set them again in project settings.";

pub(crate) fn without(map: &Map<String, Value>, key: &str) -> Map<String, Value> {
    map.iter()
        .filter(|(name, _)| *name != key)
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// Removes moved keys from one `tools` map and lists what was dropped.
pub fn without_moved_tool_keys(tools: &Map<String, Value>) -> (Map<String, Value>, Vec<String>) {
    let mut next = Map::new();
    let mut dropped = Vec::new();
    for (name, entry) in tools {
        if REMOVED.contains(&name.as_str()) {
            dropped.push(format!("tools.{name}"));
            continue;
        }
        let key = MOVED.iter().find(|(tool, _)| tool == name);
        match (key, entry.as_object()) {
            (Some((_, key)), Some(entry)) if entry.contains_key(*key) => {
                dropped.push(format!("tools.{name}.{key}"));
                let rest = without(entry, key);
                if !rest.is_empty() {
                    next.insert(name.clone(), rest.into());
                }
            }
            _ => {
                next.insert(name.clone(), entry.clone());
            }
        }
    }
    (next, dropped)
}

fn map_tools(holder: &Value, dropped: &mut Vec<String>) -> Option<Value> {
    let holder = holder.as_object()?;
    let (tools, names) = without_moved_tool_keys(holder.get("tools")?.as_object()?);
    dropped.extend(names);
    let mut result = without(holder, "tools");
    if !tools.is_empty() {
        result.insert("tools".to_owned(), tools.into());
    }
    Some(result.into())
}

/// `{ overrides: { tools } }` documents: agent settings and capabilities.
pub fn drop_moved_from_overrides(value: &Value) -> (Value, Vec<String>) {
    let mut dropped = Vec::new();
    let mut result = value.clone();
    if let Some(overrides) = map_tools(&value["overrides"], &mut dropped) {
        result["overrides"] = overrides;
    }
    (result, dropped)
}

/// Profile definitions hold `tools` in `recommendations` and `requirements`.
pub fn drop_moved_from_profile(value: &Value) -> (Value, Vec<String>) {
    let mut dropped = Vec::new();
    let mut result = value.clone();
    for section in ["recommendations", "requirements"] {
        if let Some(mapped) = map_tools(&value[section], &mut dropped) {
            result[section] = mapped;
        }
    }
    (result, dropped)
}

/// Profile v1 to v2: `description` becomes `whenToUse`; `skills.defaults` goes.
pub fn convert_profile_document(value: &Value) -> Result<Value, String> {
    let Some(object) = value.as_object() else {
        return Err("Expected a profile document".to_owned());
    };
    let mut result = object.clone();
    if let Some(description) = object.get("description") {
        if object
            .get("whenToUse")
            .is_some_and(|when| when != description)
        {
            return Err("Conflicting profile when-to-use fields".to_owned());
        }
        result.insert("whenToUse".to_owned(), description.clone());
        result.shift_remove("description");
    }
    for section in ["recommendations", "requirements"] {
        let Some(contribution) = result.get_mut(section).and_then(Value::as_object_mut) else {
            continue;
        };
        let Some(skills) = contribution
            .get_mut("skills")
            .and_then(Value::as_object_mut)
        else {
            continue;
        };
        skills.shift_remove("defaults");
        if skills.is_empty() {
            contribution.shift_remove("skills");
        }
    }
    Ok(result.into())
}

fn strict<'a>(
    value: &'a Value,
    keys: &[&str],
    what: &str,
) -> Result<&'a Map<String, Value>, String> {
    let object = value
        .as_object()
        .ok_or_else(|| format!("{what}: expected an object"))?;
    match object.keys().find(|key| !keys.contains(&key.as_str())) {
        Some(key) => Err(format!("{what}: unrecognized key \"{key}\"")),
        None => Ok(object),
    }
}

fn record<'a>(value: &'a Value, what: &str) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{what}: expected an object"))
}

/// Capabilities v2 to v3.
pub fn migrate_capabilities_v2(value: &Value) -> Result<Value, String> {
    let raw = strict(
        value,
        &["schemaVersion", "tools", "toolSettings", "skills"],
        "capabilities",
    )?;
    let mut tools = Map::new();
    if let Some(entries) = raw.get("tools") {
        for (name, entry) in record(entries, "tools")? {
            let fields = strict(entry, &["enabled", "profileId"], "tools")?;
            if fields.get("enabled").is_some_and(|v| !v.is_boolean())
                || fields.get("profileId").is_some_and(|v| !v.is_string())
            {
                return Err(format!("tools.{name}: invalid value"));
            }
            let key = match name.as_str() {
                "plan_mode_present" => "plan_present",
                "explore" => "subagents",
                name if name.starts_with("subagent_") => "subagents",
                name => name,
            };
            if tools.insert(key.to_owned(), entry.clone()).is_some() {
                return Err(format!("Duplicate renamed tool: {key}"));
            }
        }
    }
    if let Some(settings) = raw.get("toolSettings") {
        let keys = ["explain_image", "generate_image", "kroki_export"];
        for (name, settings) in strict(settings, &keys, "toolSettings")? {
            record(settings, "toolSettings")?;
            let entry = tools.entry(name.clone()).or_insert_with(|| json!({}));
            entry["settings"] = settings.clone();
        }
    }
    let mut overrides = Map::new();
    if !tools.is_empty() {
        overrides.insert("tools".to_owned(), tools.into());
    }
    if let Some(skills) = raw.get("skills") {
        let map = strict(skills, &["file", "nerve", "agentBrowser"], "skills")?;
        for entries in map.values() {
            if record(entries, "skills")?.values().any(|v| !v.is_boolean()) {
                return Err("skills: expected boolean".to_owned());
            }
        }
        if !map.is_empty() {
            overrides.insert("skills".to_owned(), skills.clone());
        }
    }
    Ok(json!({"schemaVersion": 3, "overrides": overrides}))
}

fn catalog(value: &Value) -> Result<Value, String> {
    let object = strict(value, &["schemaVersion", "profiles"], "subagents")?;
    if object.get("schemaVersion").and_then(Value::as_f64) != Some(1.0) {
        return Err("schemaVersion: Invalid input: expected 1".to_owned());
    }
    let profiles = record(&value["profiles"], "profiles")?;
    Ok(json!({"schemaVersion": 1, "profiles": profiles}))
}

/// The released subagent catalog containers; entries are validated by each profile chain.
pub fn legacy_subagent_catalog(value: &Value) -> Result<Value, String> {
    let object = record(value, "subagents").map_err(|_| "Expected subagent catalog".to_owned())?;
    let document = Value::Object(without(object, "version"));
    if value["version"].as_f64() == Some(2.0) || document.get("schemaVersion").is_some() {
        return catalog(&document);
    }
    let enabled = strict(&document, &["enabled"], "subagents")?;
    let mut profiles = Map::new();
    for (name, on) in record(enabled.get("enabled").unwrap_or(&Value::Null), "enabled")? {
        if !on.is_boolean() {
            return Err("enabled: expected boolean".to_owned());
        }
        profiles.insert(name.clone(), json!({"enabled": on}));
    }
    Ok(json!({"schemaVersion": 1, "profiles": profiles}))
}
