//! Warnings of a permission file that loads and probably does not do what was meant. Port of
//! `permission-warnings.ts`.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use serde_json::{Value, json};

use super::files::{Parsed, file_id};

/// Tools whose primary argument is a command line or a program.
const COMMAND_TOOLS: [&str; 2] = ["bash", "python_exec"];

pub struct WarningContext {
    /// Every tool name a rule can match.
    pub tool_names: HashSet<String>,
    /// Built-in and user rule set ids.
    pub rule_set_ids: BTreeSet<String>,
    pub builtin_rule_set_ids: HashSet<String>,
}

fn warning(code: &str, message: String, pointer: String) -> Value {
    json!({"level": "warning", "code": code, "message": message, "pointer": pointer})
}

fn matches_everything(matcher: &Value) -> bool {
    matcher.is_null()
        || (matcher["operator"] == "glob"
            && matcher["value"]
                .as_str()
                .is_some_and(|value| !value.is_empty() && value.chars().all(|c| c == '*')))
}

fn rule_warnings(rule: &Value, pointer: &str, context: &WarningContext, found: &mut Vec<Value>) {
    let id = rule["id"].as_str().unwrap_or_default();
    let names: Vec<&str> = rule["when"]["toolNames"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    for (index, name) in names.iter().enumerate() {
        if context.tool_names.contains(*name) {
            continue;
        }
        let near = context
            .tool_names
            .iter()
            .find(|known| known.to_lowercase() == name.to_lowercase());
        let message = match near {
            Some(near) => format!(
                "Rule \"{id}\" names the tool \"{name}\", which does not exist; rules match names exactly. Use \"{near}\"."
            ),
            None => format!(
                "Rule \"{id}\" names the tool \"{name}\", which no core tool or loaded extension provides, so the rule never matches. Correct the name, or ignore this if an extension that is switched off provides it."
            ),
        };
        found.push(warning(
            "unknown-tool-name",
            message,
            format!("{pointer}/when/toolNames/{index}"),
        ));
    }
    let when = &rule["when"];
    let command = COMMAND_TOOLS.iter().find(|tool| names.contains(tool));
    if let Some(command) = command
        && rule["enabled"] == true
        && rule["decision"] == "allow"
        && matches_everything(&when["primaryArgument"])
        && ["arguments", "baseRisks", "targets", "primaryTarget"]
            .iter()
            .all(|key| when[*key].is_null())
    {
        found.push(warning(
            "unbounded-allow",
            format!(
                "Rule \"{id}\" allows every {command} call, which can run anything. Bound it with `primaryArgument` (prefer `equals` or `in`) or `baseRisks`, unless that is what the user asked for."
            ),
            format!("{pointer}/when"),
        ));
    }
}

pub fn file_warnings(path: &Path, parsed: &Parsed, context: &WarningContext) -> Vec<Value> {
    let mut found = Vec::new();
    if let Some(rule_set) = &parsed.rule_set {
        let rule_set = serde_json::to_value(rule_set).unwrap_or_default();
        let id = rule_set["id"].as_str().unwrap_or_default();
        let name = file_id(path);
        if id != name {
            found.push(warning(
                "rule-set-id-mismatch",
                format!(
                    "The file is named \"{name}.json\" and its id is \"{id}\". Make them equal; profiles and overlays select the rule set by id."
                ),
                "/id".into(),
            ));
        }
        if context.builtin_rule_set_ids.contains(id) {
            found.push(warning(
                "rule-set-shadows-builtin",
                format!(
                    "\"{id}\" is a built-in rule set, and the built-in wins, so this file is never used. Choose another id and file name."
                ),
                "/id".into(),
            ));
        }
        for (index, rule) in rule_set["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            rule_warnings(rule, &format!("/rules/{index}"), context, &mut found);
        }
    }
    let document = serde_json::to_value(&parsed.overlay).unwrap_or_default();
    for (index, overlay) in document["overlays"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let id = overlay["ruleSetId"].as_str().unwrap_or_default();
        if !context.rule_set_ids.contains(id) {
            let available: Vec<&str> = context.rule_set_ids.iter().map(String::as_str).collect();
            found.push(warning(
                "unknown-rule-set",
                format!(
                    "No rule set has the id \"{id}\", so these rules never apply. Available: {}.",
                    available.join(", ")
                ),
                format!("/overlays/{index}/ruleSetId"),
            ));
        }
        for (rule_index, rule) in overlay["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let pointer = format!("/overlays/{index}/rules/{rule_index}");
            rule_warnings(rule, &pointer, context, &mut found);
        }
    }
    found
}
