//! Operations on settings as JSON objects, addressed by JSON pointers. Port of the
//! helpers in `contracts/src/domains/agent-configuration/schemas.ts`.

use nerve_contracts::LeadSettingsOverrides;
use serde_json::{Map, Value};

use crate::schema::{Issues, escape_pointer, normalize};

pub const SKILL_SOURCES: [&str; 4] = ["file", "nerve", "agentBrowser", "browserValet"];

/// Settings as the schema writes them: declared key order, no unknown keys.
pub fn lead_settings(value: &Value) -> Result<Value, Issues> {
    normalize::<LeadSettingsOverrides>(value)
}

fn is_atomic(pointer: &str) -> bool {
    pointer.ends_with("/model") || pointer == "/tools/bash/settings/autoPromotion"
}

/// The leaves of settings; atomic fields are leaves even when they are objects.
pub fn entries(value: &Value) -> Vec<(String, Value)> {
    fn walk(node: &Value, path: &str, out: &mut Vec<(String, Value)>) {
        match node {
            Value::Object(fields) if !is_atomic(path) => {
                for (key, child) in fields {
                    walk(child, &format!("{path}/{}", escape_pointer(key)), out);
                }
            }
            _ => out.push((path.to_owned(), node.clone())),
        }
    }
    let mut out = Vec::new();
    walk(value, "", &mut out);
    out
}

pub fn pointer_parts(pointer: &str) -> Vec<String> {
    pointer
        .get(1..)
        .unwrap_or_default()
        .split('/')
        .map(|part| part.replace("~1", "/").replace("~0", "~"))
        .collect()
}

pub fn put(target: &mut Value, pointer: &str, value: Value) {
    let keys = pointer_parts(pointer);
    let mut node = target;
    for (index, key) in keys.iter().enumerate() {
        if !node.is_object() {
            *node = Value::Object(Map::new());
        }
        let Value::Object(fields) = node else { return };
        if index == keys.len() - 1 {
            fields.insert(key.clone(), value);
            return;
        }
        node = fields
            .entry(key.clone())
            .or_insert_with(|| Value::Object(Map::new()));
    }
}

/// Removes the leaf and then every object it left empty.
pub fn remove(target: &mut Value, keys: &[String]) {
    let Value::Object(fields) = target else {
        return;
    };
    let Some((key, rest)) = keys.split_first() else {
        return;
    };
    if rest.is_empty() {
        fields.shift_remove(key);
    } else if let Some(child) = fields.get_mut(key) {
        remove(child, rest);
        if child.as_object().is_some_and(Map::is_empty) {
            fields.shift_remove(key);
        }
    }
}

/// Deep equality that ignores key order and compares numbers as JavaScript does.
pub fn equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| equal(value, other)))
        }
        _ => a == b,
    }
}

fn overlaps_path(x: &str, y: &str) -> bool {
    x == y || x.starts_with(&format!("{y}/")) || y.starts_with(&format!("{x}/"))
}

/// The pointers of `recommendations` that the requirements also decide.
pub fn requirement_overlaps(recommendations: &Value, requirements: &Value) -> Vec<String> {
    let a = entries(recommendations);
    let b = entries(requirements);
    let source = |pointer: &str| -> Option<String> {
        match pointer.strip_prefix("/skills/defaults/") {
            Some(source) => Some(source.to_owned()),
            None => pointer
                .strip_prefix("/skills/")
                .and_then(|rest| rest.split('/').next())
                .map(str::to_owned),
        }
    };
    let overlaps = |x: &str, y: &str| {
        if overlaps_path(x, y) {
            return true;
        }
        if (x.starts_with("/mcpServers/defaults") && y.starts_with("/mcpServers/servers/"))
            || (y.starts_with("/mcpServers/defaults") && x.starts_with("/mcpServers/servers/"))
        {
            return true;
        }
        source(x).is_some()
            && source(x) == source(y)
            && (x.starts_with("/skills/defaults/") || y.starts_with("/skills/defaults/"))
    };
    a.into_iter()
        .map(|(x, _)| x)
        .filter(|x| !x.is_empty() && b.iter().any(|(y, _)| !y.is_empty() && overlaps(x, y)))
        .collect()
}

/// A sparse change: values to set and pointers to reset.
pub struct Mutation<'a> {
    pub changes: &'a Value,
    /// Pointers below `/overrides`.
    pub resets: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MutationError {
    #[error("Overlapping mutation operations")]
    Overlapping,
    #[error("Required field is not editable")]
    Required,
    #[error("Reset must target a canonical merge unit")]
    Atomic,
    #[error("Unknown reset path")]
    UnknownPath,
    #[error(transparent)]
    Invalid(#[from] Issues),
}

/// Applies a mutation to sparse overrides. The store owns revision and digest checks.
pub fn apply_mutation(
    current: &Value,
    mutation: Mutation<'_>,
    requirements: &Value,
    child: bool,
) -> Result<Value, MutationError> {
    let validate = |value: &Value| -> Result<Value, Issues> {
        let parsed = lead_settings(value)?;
        if child {
            refuse_delegation(&parsed)?;
        }
        Ok(parsed)
    };
    let mut result = validate(current)?;
    let changes = validate(mutation.changes)?;
    let requirements = validate(requirements)?;
    let changed: Vec<String> = entries(&changes)
        .into_iter()
        .filter(|(pointer, _)| !pointer.is_empty())
        .map(|(pointer, _)| format!("/overrides{pointer}"))
        .collect();
    let operations: Vec<&String> = changed.iter().chain(mutation.resets).collect();
    let locks: Vec<String> = entries(&requirements)
        .into_iter()
        .filter(|(pointer, _)| !pointer.is_empty())
        .map(|(pointer, _)| format!("/overrides{pointer}"))
        .collect();
    for (index, path) in operations.iter().enumerate() {
        if operations[index + 1..]
            .iter()
            .any(|other| overlaps_path(path, other))
        {
            return Err(MutationError::Overlapping);
        }
        let skill_default_lock = locks.iter().any(|lock| {
            lock.strip_prefix("/overrides/skills/defaults/")
                .is_some_and(|source| {
                    !source.contains('/')
                        && overlaps_path(path, &format!("/overrides/skills/{source}"))
                })
        });
        let mcp_default_lock = locks.iter().any(|l| l == "/overrides/mcpServers/defaults")
            && path.starts_with("/overrides/mcpServers/servers");
        if locks.iter().any(|lock| overlaps_path(path, lock))
            || skill_default_lock
            || mcp_default_lock
            || !requirement_overlaps(&changes, &requirements).is_empty()
        {
            return Err(MutationError::Required);
        }
    }
    for pointer in mutation.resets {
        let relative = pointer.strip_prefix("/overrides").unwrap_or_default();
        let keys = pointer_parts(relative);
        let subagent_model = relative
            .strip_prefix("/subagents/")
            .and_then(|rest| rest.split_once('/'))
            .is_some_and(|(_, rest)| rest.starts_with("model/"));
        if relative.starts_with("/model/")
            || relative.starts_with("/tools/bash/settings/autoPromotion/")
            || subagent_model
        {
            return Err(MutationError::Atomic);
        }
        if !is_settings_path(&keys, child) {
            return Err(MutationError::UnknownPath);
        }
        remove(&mut result, &keys);
    }
    for (pointer, value) in entries(&changes) {
        if !pointer.is_empty() {
            put(&mut result, &pointer, value);
        }
    }
    Ok(validate(&result)?)
}

/// Child settings have no delegation and no plan presentation.
pub fn refuse_delegation(settings: &Value) -> Result<(), Issues> {
    let tools = &settings["tools"];
    let key = if !settings["subagents"].is_null() || !tools["subagents"].is_null() {
        "subagents"
    } else if !tools["plan_present"].is_null() {
        "plan_present"
    } else {
        return Ok(());
    };
    Err(Issues(vec![crate::schema::Issue::custom(
        &[key],
        format!("Unrecognized key: \"{key}\""),
    )]))
}

/// Whether a reset path names a field of the settings schema.
fn is_settings_path(keys: &[String], child: bool) -> bool {
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    if child
        && matches!(
            keys.as_slice(),
            ["subagents", ..] | ["tools", "subagents" | "plan_present", ..]
        )
    {
        return false;
    }
    const TOOLS: [&str; 7] = [
        "python_exec",
        "web_search",
        "quick_script",
        "web_fetch",
        "bash",
        "plan_present",
        "subagents",
    ];
    match keys.as_slice() {
        ["model" | "reasoningLevel" | "permissionRuleSetId"] => true,
        ["compaction" | "retry" | "cacheWarming" | "toolOutputClearing"] => true,
        ["compaction", field] => matches!(
            *field,
            "auto" | "profile" | "customTriggerPercent" | "triggerTokenLimit"
        ),
        ["retry", field] => matches!(*field, "enabled" | "maxRetries" | "baseDelayMs"),
        ["cacheWarming" | "toolOutputClearing", field] => matches!(*field, "enabled" | "mode"),
        ["tools"] => true,
        ["tools", tool] => TOOLS.contains(tool),
        ["tools", tool, "enabled"] => TOOLS.contains(tool) && *tool != "bash",
        ["tools", "python_exec" | "bash" | "plan_present", "settings"] => true,
        ["tools", "python_exec", "settings", field] => *field == "interpreterPath",
        ["tools", "plan_present", "settings", field] => *field == "approvalProfile",
        ["tools", "bash", "settings", field] => {
            matches!(*field, "shellPath" | "autoPromotion" | "maxTimeoutMs")
        }
        ["skills"] | ["skills", "defaults"] => true,
        ["skills", "defaults", source] => SKILL_SOURCES.contains(source),
        ["skills", source] => SKILL_SOURCES.contains(source),
        ["skills", source, _] => SKILL_SOURCES.contains(source),
        ["mcpServers"] | ["mcpServers", "defaults" | "servers"] => true,
        ["mcpServers", "servers", _] => true,
        ["subagents"] | ["subagents", _] => true,
        ["subagents", _, field] => matches!(*field, "enabled" | "model" | "reasoningLevel"),
        _ => false,
    }
}
