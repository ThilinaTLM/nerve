//! The layers of a server's Enabled switch and the decisions saved for it in
//! the agent settings (the web's `mcp-enablement.ts`).

use serde_json::{Map, Value, json};

use super::form::Entry;
use crate::settings::layered::Layered;

/// The pointer of a server's choice, for resets.
pub fn enabled_pointer(name: &str) -> String {
    let name = name.replace('~', "~0").replace('/', "~1");
    format!("/overrides/mcpServers/servers/{name}")
}

fn named(overrides: &Value) -> Option<&Map<String, Value>> {
    overrides.pointer("/mcpServers/servers")?.as_object()
}

/// A layer's own decision for a server: its named entry, else that layer's
/// `defaults`.
pub fn decision(overrides: &Value, name: &str) -> Option<bool> {
    named(overrides)
        .and_then(|servers| servers.get(name))
        .or_else(|| overrides.pointer("/mcpServers/defaults"))
        .and_then(Value::as_bool)
}

/// The entry's own default: below every layer; absent means on.
pub fn entry_default(entry: &Entry) -> bool {
    entry
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnabledLayers {
    pub value: Layered<bool>,
    pub user: bool,
    pub project: bool,
}

/// The layers of one server's switch. A project's own server has no User
/// switch, but the user's decision still applies to it, so it becomes the
/// default the project inherits.
pub fn layers(
    entry: &Entry,
    name: &str,
    user: &Value,
    project: Option<&Value>,
    project_owned: bool,
) -> EnabledLayers {
    let builtin = entry_default(entry);
    let user_choice = decision(user, name);
    let user = user_choice.unwrap_or(builtin);
    let project_choice = project.and_then(|overrides| decision(overrides, name));
    EnabledLayers {
        value: if project_owned {
            Layered {
                builtin_default: user,
                user: None,
                project: project_choice,
            }
        } else {
            Layered {
                builtin_default: builtin,
                user: user_choice,
                project: project_choice,
            }
        },
        user,
        project: project_choice.unwrap_or(user),
    }
}

/// A layer's named decisions for servers that are not listed: kept, shown as
/// unused.
pub fn unused_decisions(overrides: &Value, names: &[&str]) -> Vec<(String, bool)> {
    named(overrides)
        .into_iter()
        .flatten()
        .filter(|(name, _)| !names.contains(&name.as_str()))
        .filter_map(|(name, enabled)| Some((name.clone(), enabled.as_bool()?)))
        .collect()
}

/// The save that moves a layer's decision for a renamed server to its new name,
/// if it has one: the changes and the pointers to reset.
pub fn rename_change(overrides: &Value, from: &str, to: &str) -> Option<(Value, Vec<String>)> {
    let choice = named(overrides)?.get(from).filter(|_| from != to)?;
    let servers: Map<String, Value> = [(to.to_string(), choice.clone())].into_iter().collect();
    Some((
        json!({ "mcpServers": { "servers": servers } }),
        vec![enabled_pointer(from)],
    ))
}

#[cfg(test)]
#[path = "tests/enablement.rs"]
mod tests;
