//! Which tools a request offers. Port of `tool-enablement.ts` and `turn-resources.adapter.ts`.

use nerve_contracts::CapabilityToolName;
use serde_json::{Value, json};

use crate::ports::ToolSpec;

/// Tools a sub-agent never gets.
pub const CHILD_BLOCKED_TOOLS: [&str; 5] = [
    "ask_user",
    "plan_present",
    "subagent_prompt",
    "subagent_status",
    "subagent_stop",
];

fn is_subagent_tool(name: &str) -> bool {
    matches!(
        name,
        "subagent_prompt" | "subagent_status" | "subagent_stop"
    )
}

/// The capability toggle that governs a tool.
pub fn capability_for_tool(name: &str) -> &str {
    if is_subagent_tool(name) {
        "subagents"
    } else {
        name
    }
}

/// Whether resolved settings enable a tool. Tools without a toggle, and bash, are enabled.
/// The same rule decides what is advertised and what may execute.
pub fn is_tool_enabled(tool: &str, settings: &Value, missing_references: &[String]) -> bool {
    let name = capability_for_tool(tool);
    let prefix = format!("/tools/{name}/");
    if missing_references
        .iter()
        .any(|pointer| pointer.starts_with(&prefix))
    {
        return false;
    }
    if name == "bash" || serde_json::from_value::<CapabilityToolName>(name.into()).is_err() {
        return true;
    }
    settings["tools"][name]["enabled"] == true
}

/// A usable sub-agent profile: name and when to use it.
pub(super) fn with_agent_profiles(
    tools: Vec<ToolSpec>,
    usable: &[String],
    has_subagents: bool,
) -> Vec<ToolSpec> {
    if usable.is_empty() && !has_subagents {
        return tools
            .into_iter()
            .filter(|tool| !is_subagent_tool(&tool.name))
            .collect();
    }
    tools
        .into_iter()
        .map(|mut tool| {
            if tool.name != "subagent_prompt" {
                return tool;
            }
            let properties = tool
                .parameters
                .pointer_mut("/properties/assignments/items/properties")
                .and_then(Value::as_object_mut);
            if let Some(properties) = properties {
                if usable.is_empty() {
                    properties.shift_remove("profile");
                } else {
                    properties.insert("profile".into(), json!({"type": "string", "enum": usable}));
                }
            }
            if usable.is_empty() {
                tool.description = "Queue follow-up work for existing sub-agents by name. No profiles are currently usable, so new sub-agents cannot be created. Existing sub-agents keep their configuration and run asynchronously; completion notices wake you.".into();
            }
            tool
        })
        .collect()
}
