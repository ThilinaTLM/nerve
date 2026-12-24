//! How a changed profile field reads in the review dialog (a port of the
//! web's `profile-transition-diff.ts` and `configuration-source.ts`).

use serde_json::Value;

use crate::settings::TOOL_ROWS;

/// The name Settings uses for the setting at a `ProfileTransitionPreview`
/// pointer; a pointer not known here shows as it is.
pub fn field_name(pointer: &str) -> String {
    let parts: Vec<String> = pointer
        .split('/')
        .skip(1)
        .map(|part| part.replace("~1", "/").replace("~0", "~"))
        .collect();
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let known = match parts.as_slice() {
        ["appliedProfile", "instructions"] => "Instructions",
        ["model"] => "Model",
        ["reasoningLevel"] => "Reasoning",
        ["permissionRuleSetId"] => "Permissions",
        ["compaction", "auto"] => "Auto-compact",
        ["compaction", "profile"] => "Compaction strategy",
        ["compaction", "customTriggerPercent"] => "Compact at",
        ["compaction", "triggerTokenLimit"] => "Compact at token count",
        ["retry", "enabled"] => "Retry failed requests",
        ["retry", "maxRetries"] => "Maximum retries",
        ["retry", "baseDelayMs"] => "Retry delay (ms)",
        ["cacheWarming", "enabled"] => "Keep the cache warm",
        ["cacheWarming", "mode"] => "Cache: when to refresh",
        ["toolOutputClearing", "enabled"] => "Clear old tool output",
        ["toolOutputClearing", "mode"] => "Clearing strategy",
        ["mcpServers", "defaults"] => "MCP servers by default",
        ["mcpServers", "servers", name] => return format!("MCP server · {name}"),
        ["skills", "defaults", source] => match skill_source(source) {
            Some(source) => return format!("{source} skills by default"),
            None => pointer,
        },
        ["skills", source, name] => match skill_source(source) {
            Some(source) => return format!("{source} skill · {name}"),
            None => pointer,
        },
        ["tools", id, rest @ ..] => {
            let tool = match *id {
                // An extension's tool, so it has no row of its own.
                "web_search" => Some("Web search"),
                id => TOOL_ROWS.iter().find(|r| r.id == id).map(|r| r.label),
            };
            match (tool, rest) {
                (Some(tool), ["enabled"]) => return tool.to_string(),
                (Some(tool), ["settings", key]) => match tool_setting(key) {
                    Some(key) => return format!("{tool} · {key}"),
                    None => pointer,
                },
                _ => pointer,
            }
        }
        ["subagents", agent, key] => {
            let key = match *key {
                "enabled" => "Enabled",
                "model" => "Model",
                "reasoningLevel" => "Reasoning",
                _ => return pointer.to_string(),
            };
            return format!("Sub-agent {agent} · {key}");
        }
        _ => pointer,
    };
    known.to_string()
}

fn skill_source(source: &str) -> Option<&'static str> {
    Some(match source {
        "file" => "File",
        "nerve" => "Nerve",
        "agentBrowser" => "Agent Browser",
        "browserValet" => "Browser Valet",
        _ => return None,
    })
}

fn tool_setting(key: &str) -> Option<&'static str> {
    Some(match key {
        "autoPromotion" => "Automatic backgrounding",
        "maxTimeoutMs" => "Maximum timeout",
        "shellPath" => "Shell",
        "interpreterPath" => "Python executable",
        "approvalProfile" => "After approval switch to",
        _ => return None,
    })
}

pub fn change_value(value: &Value) -> String {
    match value {
        Value::Null => "Use settings".to_string(),
        Value::String(s) if s.is_empty() => "(empty)".to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// `row` with the names of permission rule sets in place of their ids;
/// `names` holds (id, name). Unknown ids stay.
pub fn with_rule_set_names(row: &Value, names: &[(String, String)]) -> Value {
    let mut row = row.clone();
    if row["pointer"] == "/permissionRuleSetId" {
        for key in ["before", "after", "value"] {
            let name = names.iter().find(|(id, _)| row[key] == id.as_str());
            if let Some((_, name)) = name {
                row[key] = name.as_str().into();
            }
        }
    }
    row
}

/// Where a setting comes from (a `FieldProvenance`). `profile` is the
/// changed profile's name and label.
fn source_label(source: &Value, profile: (&str, &str)) -> Option<String> {
    let kind = source["source"].as_str()?;
    if source["adjusted"] == true {
        return Some("Adjusted for model".to_string());
    }
    let label = match kind {
        "builtin" => "Default",
        "user" => "User",
        "project" => "Project",
        "process" => "Process",
        "recommendation" => "Recommended",
        "conversation" => "Conversation",
        "requirement" => "Required",
        "frozen" => "Frozen at creation",
        "launch" => "Launch choice",
        other => other,
    };
    Some(match source["profile"].as_str() {
        Some(name) if name == profile.0 => format!("{label} · {}", profile.1),
        Some(name) => format!("{label} · {name}"),
        None => label.to_string(),
    })
}

/// A `changedFields` row: the value's change, or that it stays, and the move
/// of the controlling source, which changes the policy by itself.
pub fn change_summary(row: &Value, profile: (&str, &str)) -> String {
    let (before, after) = (change_value(&row["before"]), change_value(&row["after"]));
    let from = source_label(&row["beforeSource"], profile);
    let to = source_label(&row["afterSource"], profile);
    let changed = before != after;
    let value = if changed {
        format!("{before} → {after}")
    } else {
        format!("{after} (unchanged)")
    };
    // Instructions have no sources.
    if (from.is_none() && to.is_none()) || (changed && from == to) {
        return value;
    }
    let unknown = || "Unavailable".to_string();
    format!(
        "{value} · set by: {} → {}",
        from.unwrap_or_else(unknown),
        to.unwrap_or_else(unknown)
    )
}

#[cfg(test)]
#[path = "tests/profile_diff.rs"]
mod tests;
