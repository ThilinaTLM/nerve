//! Permission rules that named removed tools. Port of the `removed-tools` and `launch-tool`
//! conversions and the planning selector rename.

use nerve_compat::json::WholeNumber as _;
use serde_json::{Map, Value, json};

use super::without;

struct Route {
    tool: &'static str,
    operations: &'static [&'static str],
    raw: Option<&'static str>,
}

macro_rules! route {
    ($tool:literal, [$($op:literal),*]) => {
        Route { tool: $tool, operations: &[$($op),*], raw: None }
    };
    ($tool:literal, [$($op:literal),*], $raw:literal) => {
        Route { tool: $tool, operations: &[$($op),*], raw: Some($raw) }
    };
}

const ROUTES: &[Route] = &[
    route!("jira_search_users", ["jira.users.search", "jira.users.me"]),
    route!("jira_search_issues", ["jira.issues.search"]),
    route!(
        "jira_get_issue",
        [
            "jira.issues.get",
            "jira.attachments.list",
            "jira.worklogs.list"
        ]
    ),
    route!(
        "jira_get_project",
        [
            "jira.projects.get",
            "jira.projects.list",
            "jira.fields.list"
        ]
    ),
    route!("jira_search_boards", ["jira.projects.get"], "jira"),
    route!("jira_get_board", [], "jira"),
    route!(
        "jira_get_sprint",
        ["jira.sprints.issues", "jira.projects.get"],
        "jira"
    ),
    route!("jira_download_attachment", ["jira.attachments.download"]),
    route!("jira_create_issue", ["jira.issues.create"]),
    route!(
        "jira_update_issue",
        ["jira.issues.update", "jira.issues.delete"]
    ),
    route!("jira_transition_issue", ["jira.issues.transition"]),
    route!(
        "jira_manage_comment",
        [
            "jira.comments.add",
            "jira.comments.update",
            "jira.comments.delete"
        ]
    ),
    route!(
        "jira_manage_worklog",
        [
            "jira.worklogs.add",
            "jira.worklogs.update",
            "jira.worklogs.delete"
        ]
    ),
    route!(
        "jira_manage_issue_link",
        ["jira.issues.link", "jira.issues.unlink"]
    ),
    route!(
        "jira_manage_attachment",
        ["jira.attachments.upload", "jira.attachments.delete"]
    ),
    route!(
        "jira_manage_sprint",
        [
            "jira.sprints.create",
            "jira.sprints.update",
            "jira.sprints.start",
            "jira.sprints.close",
            "jira.sprints.delete"
        ]
    ),
    route!(
        "jira_manage_backlog",
        ["jira.issues.move", "jira.issues.rank"]
    ),
    route!("confluence_search_spaces", ["confluence.spaces.search"]),
    route!(
        "confluence_search_pages",
        ["confluence.pages.search", "confluence.pages.get"]
    ),
    route!(
        "confluence_get_page",
        [
            "confluence.pages.get",
            "confluence.comments.list",
            "confluence.attachments.list"
        ]
    ),
    route!("confluence_download_page", ["confluence.pages.download"]),
    route!("confluence_create_page", ["confluence.pages.create"]),
    route!(
        "confluence_update_page",
        ["confluence.pages.update", "confluence.pages.move"]
    ),
    route!(
        "confluence_manage_comment",
        [
            "confluence.comments.add",
            "confluence.comments.reply",
            "confluence.comments.update",
            "confluence.comments.delete",
            "confluence.comments.resolve"
        ]
    ),
    route!(
        "confluence_manage_page",
        ["confluence.pages.delete", "confluence.pages.restore"]
    ),
    route!(
        "confluence_manage_label",
        ["confluence.labels.add", "confluence.labels.remove"]
    ),
    route!("confluence_manage_restriction", [], "confluence"),
    route!(
        "confluence_manage_attachment",
        [
            "confluence.attachments.upload",
            "confluence.attachments.delete"
        ],
        "confluence"
    ),
    route!("kroki_export", ["diagram.render"]),
    route!("generate_image", ["imagegen.generate"]),
];

/// Filters whose meaning depends on the removed tool's own schema or risk category.
const SCHEMA_FILTERS: [&str; 5] = [
    "arguments",
    "primaryArgument",
    "primaryTarget",
    "targets",
    "baseRisks",
];

fn route(name: &str) -> Option<&'static Route> {
    ROUTES.iter().find(|route| route.tool == name)
}

fn unique(values: impl Iterator<Item = Value>) -> Vec<Value> {
    let mut result: Vec<Value> = Vec::new();
    for value in values {
        if !result.contains(&value) {
            result.push(value);
        }
    }
    result
}

/// The operations that carry a decision over to `quick_script`. An allow never widens to raw
/// requests; a deny or prompt does, or the raw recipes would escape it.
fn operations_for(tools: &[&str], decision: &Value) -> Vec<String> {
    let mut operations: Vec<String> = Vec::new();
    for route in tools.iter().filter_map(|tool| route(tool)) {
        let raw = route
            .raw
            .filter(|_| decision != "allow")
            .map(|raw| format!("{raw}.request"));
        for operation in route
            .operations
            .iter()
            .map(|op| (*op).to_owned())
            .chain(raw)
        {
            if !operations.contains(&operation) {
                operations.push(operation);
            }
        }
    }
    operations
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => nerve_compat::json::stringify_value(other),
    }
}

/// A priority no other rule of the same enforcement uses, as close to the old as possible.
fn free_priority(rules: &[&Value], rule: &Value) -> Result<i64, String> {
    let wanted = rule["priority"].whole_i64().unwrap_or(0);
    let taken: Vec<(String, String)> = rules
        .iter()
        .map(|other| (text(&other["enforcement"]), text(&other["priority"])))
        .collect();
    let enforcement = text(&rule["enforcement"]);
    for distance in 1..=2_000 {
        for candidate in [wanted - distance, wanted + distance] {
            if (-1_000..=1_000).contains(&candidate)
                && !taken.contains(&(enforcement.clone(), candidate.to_string()))
            {
                return Ok(candidate);
            }
        }
    }
    Err("No free rule priority".to_owned())
}

/// Whether a `write` base risk also covered external writes before they had their own.
fn write_rule_covered_scripts(rule: &Value) -> bool {
    match rule["when"]["toolNames"].as_array() {
        Some(names) => names.iter().any(|name| {
            matches!(
                name.as_str(),
                Some("quick_script" | "async_bash" | "launch")
            )
        }),
        None => rule["decision"] == "deny" || rule["decision"] == "prompt",
    }
}

fn id_of(value: String) -> String {
    value.chars().take(128).collect()
}

/// Rewrites rules naming removed tools, in one `rules` array. Returns whether anything changed.
pub fn convert_removed_tool_rules(
    rules: &[Value],
    loss: &mut dyn FnMut(String),
) -> Result<(Vec<Value>, bool), String> {
    let mut result = rules.to_vec();
    let mut additions: Vec<Value> = Vec::new();
    let mut changed = false;
    for index in 0..result.len() {
        if !result[index]["when"].is_object() {
            continue;
        }
        let covered = write_rule_covered_scripts(&result[index]);
        let id = text(&result[index]["id"]);
        let decision = result[index]["decision"].clone();
        let when = &mut result[index]["when"];
        if let Some(risks) = when["baseRisks"].as_array().cloned()
            && risks.iter().any(|risk| risk == "network")
        {
            let renamed = risks.into_iter().map(|risk| {
                if risk == "network" {
                    "external_read".into()
                } else {
                    risk
                }
            });
            when["baseRisks"] = unique(renamed).into();
            changed = true;
        }
        if let Some(risks) = when.get_mut("baseRisks").and_then(Value::as_array_mut)
            && !risks.iter().any(|risk| risk == "external_write")
            && (risks.iter().any(|risk| risk == "unknown")
                || (risks.iter().any(|risk| risk == "write") && covered))
        {
            risks.push("external_write".into());
            changed = true;
        }
        if let Some(groups) = when["toolGroups"].as_array().cloned() {
            let renamed = unique(groups.iter().map(|group| match group.as_str() {
                Some("imageGeneration") => "imagegen".into(),
                Some("diagramExport") => "diagram".into(),
                _ => group.clone(),
            }));
            if renamed != groups {
                when["toolGroups"] = renamed.into();
                changed = true;
            }
        }
        let names: Vec<String> = when["toolNames"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect();
        let removed: Vec<&str> = names
            .iter()
            .map(String::as_str)
            .filter(|name| route(name).is_some())
            .collect();
        if removed.is_empty() {
            continue;
        }
        changed = true;
        let operations = operations_for(&removed, &decision);
        let problem = if SCHEMA_FILTERS.iter().any(|key| when.get(key).is_some()) {
            Some("matches on the removed tool's arguments, targets or risk category")
        } else if operations.is_empty() {
            Some("has no typed operation to allow (only raw requests replace it)")
        } else {
            None
        };
        if let Some(problem) = problem {
            loss(format!(
                "Permission rule \"{id}\" names {} and {problem}; it was disabled. Recreate it for quick_script operations",
                removed.join(", ")
            ));
            result[index]["enabled"] = false.into();
            continue;
        }
        let matcher = match operations.as_slice() {
            [one] => json!({"operator": "glob", "value": one}),
            many => json!({"operator": "in", "value": many}),
        };
        let mut converted_when: Map<String, Value> =
            without(when.as_object().unwrap_or(&Map::new()), "toolNames");
        converted_when.insert("toolNames".to_owned(), json!(["quick_script"]));
        converted_when.insert("primaryArgument".to_owned(), matcher);
        let kept: Vec<&String> = names.iter().filter(|name| route(name).is_none()).collect();
        if kept.is_empty() {
            result[index]["when"] = converted_when.into();
            continue;
        }
        when["toolNames"] = json!(kept);
        let mut converted = result[index].clone();
        converted["when"] = converted_when.into();
        converted["id"] = id_of(format!("{id}-quick-script")).into();
        let all: Vec<&Value> = result.iter().chain(additions.iter()).collect();
        converted["priority"] = free_priority(&all, &result[index])?.into();
        additions.push(converted);
    }
    result.extend(additions);
    Ok((result, changed))
}

const MATCHERS: [&str; 4] = ["primaryArgument", "arguments", "primaryTarget", "targets"];

/// Drops the removed `launch` tool from rules; a rule naming only it is removed.
pub fn drop_launch_tool_rules(rules: &[Value], loss: &mut dyn FnMut(String)) -> (Vec<Value>, bool) {
    const CHECKED: &str =
        "Launches now run through quick_script launches.* calls and are checked as bash commands.";
    let mut changed = false;
    let mut kept = Vec::new();
    for rule in rules {
        let names = rule["when"]["toolNames"].as_array();
        let Some(names) = names.filter(|names| names.iter().any(|name| name == "launch")) else {
            kept.push(rule.clone());
            continue;
        };
        changed = true;
        let rest: Vec<&Value> = names.iter().filter(|name| *name != "launch").collect();
        let id = text(&rule["id"]);
        if rest.is_empty() {
            loss(format!(
                "Permission rule \"{id}\" named only the removed launch tool and was removed. {CHECKED}"
            ));
            continue;
        }
        let scoped = MATCHERS.iter().any(|key| rule["when"].get(key).is_some());
        let mut next = rule.clone();
        if scoped {
            next["enabled"] = false.into();
        }
        next["when"]["toolNames"] = json!(rest);
        kept.push(next);
        loss(if scoped {
            format!(
                "Permission rule \"{id}\" named the removed launch tool; the name was dropped and the rule was disabled because its argument or target matchers were written for launch. Review it before enabling. {CHECKED}"
            )
        } else {
            format!(
                "Permission rule \"{id}\" named the removed launch tool; the name was dropped and the rule still applies to its other tools. {CHECKED}"
            )
        });
    }
    (kept, changed)
}

/// A conversion of one `rules` array, saying whether it changed.
pub type RulesConversion<'a> = dyn FnMut(&[Value]) -> Result<(Vec<Value>, bool), String> + 'a;

/// Applies a rules conversion to every overlay of an overlay document.
pub fn map_overlay_rules(
    document: &Value,
    convert: &mut RulesConversion<'_>,
) -> Result<Value, String> {
    let mut result = document.clone();
    if let Some(overlays) = result["overlays"].as_array_mut() {
        for overlay in overlays {
            if let Some(rules) = overlay["rules"].as_array() {
                let (rules, changed) = convert(rules)?;
                if changed {
                    overlay["rules"] = rules.into();
                }
            }
        }
    }
    Ok(result)
}
