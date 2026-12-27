//! Reads what a user pastes into the Add server dialog (the web's
//! `mcp-paste.ts`): an `mcpServers` snippet as server READMEs show it (with or
//! without the outer braces), a `{ "name": { ... } }` map, or one entry.

use serde_json::{Map, Value};

use super::form::Entry;

#[derive(Clone, PartialEq)]
pub struct PastedServer {
    pub name: Option<String>,
    pub entry: Entry,
}

#[derive(Clone, PartialEq)]
pub struct Pasted {
    pub servers: Vec<PastedServer>,
    /// Fields of other clients' entries that Nerve does not read.
    pub ignored: Vec<String>,
}

fn looks_like_entry(value: &Map<String, Value>) -> bool {
    ["command", "url"]
        .iter()
        .any(|key| value.get(*key).is_some_and(Value::is_string))
}

/// JavaScript's `String(value)`, for the values JSON can hold.
fn string_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items.iter().map(string_of).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
        other => other.to_string(),
    }
}

/// The fields of one pasted entry that Nerve reads; the rest are reported.
fn entry_of(raw: &Map<String, Value>, ignored: &mut Vec<String>) -> Entry {
    let mut entry = Entry::new();
    let mut set = |key: &str, value: Value| {
        entry.insert(key.to_string(), value);
    };
    if let Some(command) = raw.get("command").filter(|v| v.is_string()) {
        set("command", command.clone());
    } else if let Some(url) = raw.get("url").filter(|v| v.is_string()) {
        set("url", url.clone());
        set("type", "http".into());
    }
    let strings = |value: &Value| {
        value.as_object().map(|record| {
            Value::Object(
                record
                    .iter()
                    .map(|(k, v)| (k.clone(), string_of(v).into()))
                    .collect(),
            )
        })
    };
    if let Some(args) = raw.get("args").and_then(Value::as_array) {
        set(
            "args",
            args.iter()
                .map(|a| Value::from(string_of(a)))
                .collect::<Vec<_>>()
                .into(),
        );
    }
    if let Some(env) = raw.get("env").and_then(strings) {
        set("env", env);
    }
    if let Some(cwd) = raw.get("cwd").filter(|v| v.is_string()) {
        set("cwd", cwd.clone());
    }
    if let Some(headers) = raw.get("headers").and_then(strings) {
        set("headers", headers);
    }
    for (key, keep) in [
        ("enabled", Value::is_boolean as fn(&Value) -> bool),
        ("description", Value::is_string),
        ("timeout", Value::is_number),
    ] {
        if let Some(value) = raw.get(key).filter(|v| keep(v)) {
            set(key, value.clone());
        }
    }
    const KNOWN: [&str; 10] = [
        "type",
        "command",
        "args",
        "env",
        "cwd",
        "url",
        "headers",
        "enabled",
        "description",
        "timeout",
    ];
    for key in raw.keys() {
        if !KNOWN.contains(&key.as_str()) && !ignored.contains(key) {
            ignored.push(key.clone());
        }
    }
    entry
}

fn parse_loose(text: &str) -> serde_json::Result<Value> {
    let trimmed = text.trim();
    serde_json::from_str(trimmed).or_else(|error| {
        // A README often shows `"name": { ... }` without the outer braces.
        if trimmed.starts_with('{') {
            Err(error)
        } else {
            serde_json::from_str(&format!("{{{trimmed}}}"))
        }
    })
}

pub fn parse(text: &str) -> Result<Pasted, &'static str> {
    if text.trim().is_empty() {
        return Err("Paste a JSON snippet.");
    }
    let value = parse_loose(text).map_err(|_| "That is not valid JSON.")?;
    let Some(value) = value.as_object() else {
        return Err("Expected a JSON object.");
    };
    let mut ignored = Vec::new();
    if looks_like_entry(value) {
        let entry = entry_of(value, &mut ignored);
        return Ok(Pasted {
            servers: vec![PastedServer { name: None, entry }],
            ignored,
        });
    }
    let map = ["mcpServers", "servers"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_object))
        .unwrap_or(value);
    let servers: Vec<_> = map
        .iter()
        .filter_map(|(name, raw)| Some((name, raw.as_object()?)))
        .filter(|(_, raw)| looks_like_entry(raw))
        .map(|(name, raw)| PastedServer {
            name: Some(name.clone()),
            entry: entry_of(raw, &mut ignored),
        })
        .collect();
    if servers.is_empty() {
        return Err(
            "No server found. Paste an \"mcpServers\" snippet or one entry with a \"command\" or \"url\".",
        );
    }
    Ok(Pasted { servers, ignored })
}

#[cfg(test)]
#[path = "tests/paste.rs"]
mod tests;
