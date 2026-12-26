//! Review lines of permission rule sets and overlays. Port of `summarize-permissions.ts`.

use serde_json::Value;

use super::lines::{Line, code, code_list, line};

/// At most this many rules get a line of their own; the rest are counted.
const MAX_RULE_LINES: usize = 12;

fn root_name(root: &str) -> &str {
    match root {
        "project" => "the project",
        "nerve_home" => "the Nerve home folder",
        "nerve_data" => "Nerve's data folder",
        "plans" => "the plans folder",
        other => other,
    }
}

fn risk_phrase(risk: &str) -> &str {
    match risk {
        "read" => "reading",
        "write" => "file changes",
        "external_read" => "reading from outside services",
        "external_write" => "changes to outside services",
        "secret" => "reading secrets",
        "destructive" => "destructive actions",
        "deployment" => "deployments",
        "agent_spawn" => "starting sub-agents",
        "interaction" => "questions to you",
        "unknown" => "calls Nerve cannot classify",
        other => other,
    }
}

fn kind_phrase(kind: &str) -> &str {
    match kind {
        "filesystem" => "file access",
        "command" => "shell commands",
        "code" => "running code",
        "external_read" => "reading from outside services",
        "interaction" => "questions to you",
        "orchestration" => "sub-agent work",
        "deployment" => "deployments",
        "integration" => "integration calls",
        "other" => "other tools",
        other => other,
    }
}

/// Risks whose calls change something.
const ACTING_RISKS: [&str; 7] = [
    "write",
    "external_write",
    "secret",
    "destructive",
    "deployment",
    "agent_spawn",
    "unknown",
];
/// Risks wide enough to warn about when allowed with no narrower condition.
const BROAD_RISKS: [&str; 4] = ["external_write", "secret", "destructive", "deployment"];
const SHELL_TOOLS: [&str; 2] = ["bash", "async_bash"];
const ACTING_TOOLS: [&str; 5] = ["bash", "async_bash", "python_exec", "edit", "write"];

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.as_str().map(str::to_owned))
        .collect()
}

fn matchers(when: &Value) -> Vec<&Value> {
    [&when["primaryTarget"], &when["targets"]["matcher"]]
        .into_iter()
        .filter(|matcher| !matcher.is_null())
        .collect()
}

fn unconditional(when: &Value) -> bool {
    when.as_object().is_none_or(serde_json::Map::is_empty)
}

/// A command pattern that starts with a wildcard matches nearly any command line.
fn wide_glob(pattern: &str) -> bool {
    pattern.starts_with(['*', '?', '{', '['])
}

/// What the primary argument (a command line) narrows the rule to, and whether it is wide.
fn command_phrase(when: &Value) -> (String, bool) {
    let matcher = &when["primaryArgument"];
    if matcher.is_null() {
        return ("any shell command".into(), true);
    }
    let text = |value: &Value| {
        value
            .as_str()
            .map_or_else(|| nerve_compat::json::stringify_value(value), str::to_owned)
    };
    let value = &matcher["value"];
    match matcher["operator"].as_str() {
        Some("equals" | "in") => {
            let values: Vec<String> = match value.as_array() {
                Some(all) => all.iter().map(text).collect(),
                None => vec![text(value)],
            };
            (code_list(&values), false)
        }
        Some("glob") => {
            let pattern = text(value);
            (
                format!("commands matching {}", code(&pattern)),
                wide_glob(&pattern),
            )
        }
        _ => ("shell commands with a condition".into(), false),
    }
}

fn target_phrase(matcher: &Value) -> String {
    let access = match matcher["access"].as_str() {
        Some("write") => "changes to",
        Some("read") => "reads of",
        _ => "access to",
    };
    let root = matcher["root"].as_str().map(root_name);
    match matcher["pattern"].as_str().filter(|p| !p.is_empty()) {
        Some(pattern) => {
            let within = root.map(|root| format!(" in {root}")).unwrap_or_default();
            format!("{access} {}{within}", code(pattern))
        }
        None => format!("{access} {}", root.unwrap_or("files")),
    }
}

fn tool_phrase(when: &Value) -> String {
    let phrases = |key: &str, phrase: fn(&str) -> &str| {
        let all = strings(&when[key]);
        all.iter().map(|v| phrase(v)).collect::<Vec<_>>().join(", ")
    };
    if !when["toolNames"].is_null() {
        code_list(&strings(&when["toolNames"]))
    } else if !when["toolGroups"].is_null() {
        format!("{} calls", code_list(&strings(&when["toolGroups"])))
    } else if !when["toolKinds"].is_null() {
        phrases("toolKinds", kind_phrase)
    } else if !when["baseRisks"].is_null() {
        phrases("baseRisks", risk_phrase)
    } else {
        "calls with a condition".into()
    }
}

struct Allowed {
    phrase: String,
    broad: bool,
    acting: bool,
}

/// What an `allow` rule lets through, and whether that is wide.
fn describe_allow(when: &Value) -> Allowed {
    let allowed = |phrase: String, broad, acting| Allowed {
        phrase,
        broad,
        acting,
    };
    if unconditional(when) {
        return allowed("every call".into(), true, true);
    }
    let names = strings(&when["toolNames"]);
    let has = |set: &[&str]| names.iter().any(|name| set.contains(&name.as_str()));
    let kinds = strings(&when["toolKinds"]);
    let shell = has(&SHELL_TOOLS) || (names.is_empty() && kinds.iter().any(|k| k == "command"));
    if shell {
        let (phrase, wide) = command_phrase(when);
        return allowed(phrase, wide && when["arguments"].is_null(), true);
    }
    if has(&["python_exec"]) {
        let broad = when["arguments"].is_null() && when["primaryArgument"].is_null();
        return allowed("any Python code".into(), broad, true);
    }
    let found = matchers(when);
    let rooted = |root: &str| found.iter().any(|m| m["root"] == root);
    if rooted("nerve_home") || rooted("nerve_data") {
        let home = found
            .iter()
            .find(|m| m["root"] == "nerve_home" || m["root"] == "nerve_data");
        let phrase = home.map(|m| target_phrase(m)).unwrap_or_default();
        return allowed(phrase, true, true);
    }
    let risks = strings(&when["baseRisks"]);
    let targetless = found.is_empty() && when["arguments"].is_null();
    let phrase = found
        .first()
        .map_or_else(|| tool_phrase(when), |m| target_phrase(m));
    let broad = targetless && risks.iter().any(|r| BROAD_RISKS.contains(&r.as_str()));
    let plans_only = !found.is_empty() && found.iter().all(|m| m["root"] == "plans");
    let acting = !plans_only
        && (risks.iter().any(|r| ACTING_RISKS.contains(&r.as_str()))
            || has(&ACTING_TOOLS)
            || kinds
                .iter()
                .any(|k| matches!(k.as_str(), "command" | "code" | "deployment")));
    allowed(phrase, broad, acting)
}

/// What a `prompt` or `deny` rule covers.
fn describe_covered(when: &Value) -> String {
    if unconditional(when) {
        return "everything else".into();
    }
    let names = strings(&when["toolNames"]);
    if names
        .iter()
        .any(|name| SHELL_TOOLS.contains(&name.as_str()))
    {
        return command_phrase(when).0;
    }
    match matchers(when).first() {
        Some(matcher) => target_phrase(matcher),
        None => tool_phrase(when),
    }
}

fn rule_line(rule: &Value, suffix: &str) -> Line {
    let when = &rule["when"];
    if rule["decision"] == "allow" {
        let allowed = describe_allow(when);
        let text = format!("Allows {} without asking{suffix}", allowed.phrase);
        return line(text, allowed.broad, None);
    }
    let verb = if rule["decision"] == "prompt" {
        "Asks before"
    } else {
        "Refuses"
    };
    let text = format!("{verb} {}{suffix}", describe_covered(when));
    line(text, false, None)
}

fn rule_lines(rules: &Value, suffix: &str) -> Vec<Line> {
    // Broad rules first so a long file never hides them behind the cut.
    let mut all: Vec<Line> = rules
        .as_array()
        .into_iter()
        .flatten()
        .filter(|rule| rule["enabled"] == true)
        .map(|rule| rule_line(rule, suffix))
        .collect();
    all.sort_by_key(|line| !line.broad);
    let more = all.len().saturating_sub(MAX_RULE_LINES);
    all.truncate(MAX_RULE_LINES);
    if more > 0 {
        let noun = if more == 1 { "rule" } else { "rules" };
        all.push(line(format!("And {more} more {noun}"), false, None));
    }
    all
}

pub(super) fn rule_set_lines(rule_set: &Value) -> Vec<Line> {
    let mut lines = rule_lines(&rule_set["rules"], "");
    if rule_set["enabled"] != true {
        lines.push(line("Disabled: it cannot be selected", false, None));
    }
    lines
}

/// With several rule sets each line names its own.
pub(super) fn overlay_lines(document: &Value) -> Vec<Line> {
    let overlays: Vec<&Value> = document["overlays"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    let many = overlays.len() > 1;
    let lines: Vec<Line> = overlays
        .iter()
        .flat_map(|overlay| {
            let id = overlay["ruleSetId"].as_str().unwrap_or_default();
            let suffix = if many {
                format!(" while {} is selected", code(id))
            } else {
                String::new()
            };
            rule_lines(&overlay["rules"], &suffix)
        })
        .collect();
    if lines.is_empty() {
        return vec![line("Adds no rules", false, None)];
    }
    lines
}

/// Whether selecting this rule set lets an agent run commands or edit files without asking.
pub(super) fn acts_without_asking(rule_set: &Value) -> bool {
    rule_set["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|rule| {
            if rule["enabled"] != true || rule["decision"] != "allow" {
                return false;
            }
            let allowed = describe_allow(&rule["when"]);
            allowed.broad || allowed.acting
        })
}
