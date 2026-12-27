//! Review lines of agent profiles and `agent.json`. Port of `summarize-agent.ts`.

use serde_json::Value;

use super::lines::{Line, code, code_list, line};
use super::permissions::acts_without_asking;

/// A rule set by id, or `None` when there is none.
pub(super) type RuleSets<'a> = dyn Fn(&str) -> Option<Value> + 'a;

const TOGGLED_TOOLS: [&str; 4] = ["python_exec", "web_search", "web_fetch", "quick_script"];

fn rule_set_line(id: &str, verb: &str, rule_sets: &RuleSets<'_>) -> Line {
    match rule_sets(id) {
        None => line(
            format!("{verb} the rule set {}, which does not exist", code(id)),
            false,
            None,
        ),
        Some(rules) if acts_without_asking(&rules) => line(
            format!(
                "Runs without asking: {} the {} rule set",
                verb.to_lowercase(),
                code(id)
            ),
            true,
            Some("Runs without asking"),
        ),
        Some(_) => line(
            format!("{verb} the {} rule set", code(id)),
            false,
            Some("Sets the permission rules"),
        ),
    }
}

fn enabled_names(map: &Value) -> impl Iterator<Item = String> {
    map.as_object()
        .into_iter()
        .flatten()
        .filter(|(_, on)| **on == true)
        .map(|(name, _)| name.clone())
}

fn plural(count: usize, one: &'static str, many: &'static str) -> &'static str {
    if count == 1 { one } else { many }
}

/// Settings both profiles and `agent.json` can carry.
fn settings_lines(settings: &Value, verb: &str, rule_sets: &RuleSets<'_>) -> Vec<Line> {
    let mut lines = Vec::new();
    if let Some(id) = settings["permissionRuleSetId"].as_str() {
        lines.push(rule_set_line(id, verb, rule_sets));
    }
    if settings["tools"]["subagents"]["enabled"] == true {
        let text = "Turns on delegation to sub-agents";
        lines.push(line(text, true, Some("Turns on delegation")));
    }
    let level = settings["reasoningLevel"].as_str();
    if let Some(model) = settings["model"]["modelId"].as_str() {
        let thinking = level.map(|l| format!(", thinking {l}")).unwrap_or_default();
        let text = format!("Uses {}{thinking}", code(model));
        lines.push(line(text, false, Some("Picks a model")));
    } else if let Some(level) = level {
        let text = format!("Sets thinking to {level}");
        lines.push(line(text, false, Some("Sets thinking")));
    }
    let on: Vec<&str> = TOGGLED_TOOLS
        .into_iter()
        .filter(|tool| settings["tools"][tool]["enabled"] == true)
        .collect();
    if !on.is_empty() {
        let text = format!("Turns on {}", code_list(&on));
        lines.push(line(text, false, Some("Turns on tools")));
    }
    let skills: Vec<String> = settings["skills"]
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(_, group)| enabled_names(group))
        .collect();
    if !skills.is_empty() {
        let noun = plural(skills.len(), "skill", "skills");
        let text = format!("Turns on the {} {noun}", code_list(&skills));
        lines.push(line(text, false, Some("Turns on skills")));
    }
    let servers: Vec<String> = enabled_names(&settings["mcpServers"]["servers"]).collect();
    if !servers.is_empty() {
        let noun = plural(servers.len(), "server", "servers");
        let text = format!("Turns on the MCP {noun} {}", code_list(&servers));
        lines.push(line(text, false, Some("Turns on MCP servers")));
    }
    lines
}

pub(super) fn profile_lines(profile: &Value, project: bool, rule_sets: &RuleSets<'_>) -> Vec<Line> {
    let place = if project {
        "this project"
    } else {
        "every project"
    };
    let mut lines = settings_lines(&profile["requirements"], "Requires", rule_sets);
    let recommended = &profile["recommendations"];
    lines.extend(settings_lines(recommended, "Recommends", rule_sets));
    let usable = profile["usableBy"].as_str().unwrap_or_default();
    let offered = match usable {
        "lead" => format!("Selectable as the main agent in {place}"),
        "subagent" => format!("Offered to main agents in {place} with delegation on"),
        _ => format!("Selectable as the main agent and offered as a sub-agent in {place}"),
    };
    lines.push(if usable != "lead" && profile["enabled"] == false {
        line(
            format!("Not offered as a sub-agent until you turn it on in {place}"),
            false,
            Some("Off until you turn it on"),
        )
    } else {
        let short = if usable == "lead" {
            "Main agent profile"
        } else {
            "Offered as a sub-agent"
        };
        line(offered, false, Some(short))
    });
    let text = profile["instructions"].as_str().unwrap_or_default().trim();
    if !text.is_empty() {
        let count = text.split('\n').count();
        let noun = plural(count, "line", "lines");
        let text = format!("{count} {noun} of instructions");
        lines.push(line(text, false, Some("Has instructions")));
    }
    lines
}

/// `sub_agent_rules` gives the rule set a sub-agent profile asks for.
pub(super) fn preference_lines(
    preferences: &Value,
    rule_sets: &RuleSets<'_>,
    sub_agent_rules: &dyn Fn(&str) -> Option<String>,
) -> Vec<Line> {
    let overrides = &preferences["overrides"];
    let mut lines = settings_lines(overrides, "Uses", rule_sets);
    for (name, entry) in overrides["subagents"].as_object().into_iter().flatten() {
        if entry["enabled"] != true {
            continue;
        }
        let rules = sub_agent_rules(name).and_then(|id| rule_sets(&id));
        lines.push(if rules.is_some_and(|rules| acts_without_asking(&rules)) {
            line(
                format!(
                    "Turns on the sub-agent {}, which runs without asking",
                    code(name)
                ),
                true,
                Some("Turns on an autonomous agent"),
            )
        } else {
            line(
                format!("Turns on the sub-agent {}", code(name)),
                false,
                Some("Turns on a sub-agent"),
            )
        });
    }
    lines
}
