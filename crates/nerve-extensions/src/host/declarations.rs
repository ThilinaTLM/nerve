//! The tool definitions this crate owns: `quick_script` and the extensions' direct tools.

use super::definition::{Extension, ToolData};
use super::tools::{risk_of, view_of};
use crate::script::MethodRisk;
use nerve_tools::catalog::ToolDefinition;
use serde_json::{Value, json};

const QUICK_SCRIPT_PARAMETERS: &str = r#"{"type":"object","required":["code"],"properties":{"code":{"type":"string","description":"JavaScript ES module with top-level await, up to 100 KB. Output is what it prints with console.log plus the value of its last expression (or a top-level `return`)."},"timeout":{"type":"integer","default":120,"description":"Seconds; values above 600 are clamped to 600."}},"additionalProperties":false}"#;

fn parse(mut definition: Value, parameters: &str) -> Result<ToolDefinition, String> {
    definition["parameters"] = Value::Null;
    let text = definition.to_string();
    // `parameters` is kept byte for byte.
    let text = text.replacen(
        "\"parameters\":null",
        &format!("\"parameters\":{parameters}"),
        1,
    );
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// `quick_script`, with the description a conversation replaces by its own.
pub fn quick_script_definition() -> Result<ToolDefinition, String> {
    parse(
        json!({
            "name": "quick_script",
            "label": "Quick script",
            "description": "Run a sandboxed JavaScript script (ES module, top-level await) that calls the SDK namespaces of the configured extensions; only its output returns.",
            "group": "quickScript",
            "baseRisk": "external_read",
            "traits": ["write_capable", "credentialed", "long_running"],
            "executionKind": "local",
            "executionMode": "parallel",
            "permissionMetadata": {
                "kind": "integration",
                "groups": ["quickScript"],
                "baseRisk": "external_read",
                "primaryArguments": ["code"],
                "targetKinds": ["whole_tool"],
                "primaryTargetComplete": true,
            },
            "agentResult": { "profile": "script_output", "overflow": "head_tail" },
        }),
        QUICK_SCRIPT_PARAMETERS,
    )
}

/// The definition of a direct tool of an extension.
pub fn tool_definition(extension: &Extension, tool: &ToolData) -> Result<ToolDefinition, String> {
    let risk = risk_of(extension, tool);
    let (base, fixed) = match risk {
        MethodRisk::None | MethodRisk::Read => ("read", "read"),
        MethodRisk::ExternalRead => ("external_read", "external_read"),
        MethodRisk::Write => ("workspace_write", "write"),
        MethodRisk::ExternalWrite => ("external_write", "external_write"),
        MethodRisk::Destructive => ("destructive", "destructive"),
    };
    let read_only = matches!(base, "read" | "external_read");
    let mut groups = vec![extension.id.clone()];
    if let Some((namespace, _)) = tool.method.as_deref().and_then(|m| m.split_once('.'))
        && namespace != extension.id
    {
        groups.push(namespace.to_owned());
    }
    let primary: Vec<&String> = tool.parameters["properties"]
        .as_object()
        .into_iter()
        .flat_map(|p| p.keys())
        .take(1)
        .collect();
    let view = view_of(tool);
    let sections = view["sections"].as_array();
    let links = sections.is_some_and(|s| s.iter().any(|s| s["type"] == "links"));
    let result = if links {
        json!({ "profile": "search_summaries", "overflow": "item_aware" })
    } else {
        json!({ "profile": "network_prose", "overflow": "head" })
    };
    parse(
        json!({
            "name": tool.name,
            "label": tool.label.as_ref().unwrap_or(&tool.name),
            "description": tool.description,
            "group": "extension",
            "extension": { "id": extension.id, "name": extension.name, "view": view },
            "baseRisk": base,
            "traits": ["credentialed", if read_only { "read_only_network" } else { "write_capable" }],
            "permissionMetadata": {
                "kind": "integration",
                "groups": groups,
                "baseRisk": fixed,
                "primaryArguments": primary,
                "targetKinds": ["whole_tool"],
                "primaryTargetComplete": true,
            },
            "agentResult": result,
            "executionKind": "local",
            "executionMode": "parallel",
        }),
        &nerve_compat::json::stringify_value(&tool.parameters),
    )
}

#[cfg(test)]
#[path = "tests/declarations.rs"]
mod tests;
