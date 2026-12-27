//! Permission rules as the daemon reads them: the rule schema
//! (`permissionRuleSchema` and the overlay restrictions of
//! `packages/contracts`) and the page's wording (the web's
//! `permission-rule-sets-view.ts`).
//!
//! Rules stay raw JSON from the daemon to the editor and back. A typed copy
//! would drop a condition it does not know, and a rule with fewer conditions
//! matches more calls.

use serde_json::{Map, Value, json};

const TOOL_KINDS: &[&str] = &[
    "filesystem",
    "command",
    "code",
    "external_read",
    "interaction",
    "orchestration",
    "deployment",
    "integration",
    "other",
];
const RISKS: &[&str] = &[
    "read",
    "write",
    "external_read",
    "external_write",
    "secret",
    "destructive",
    "deployment",
    "agent_spawn",
    "interaction",
    "unknown",
];
const TARGET_KINDS: &[&str] = &["path", "url", "agent", "resource", "whole_tool"];
const PATH_ROOTS: &[&str] = &["project", "nerve_home", "nerve_data", "plans"];
/// Rules in one overlay, and in the whole `permissions.json`.
const MAX_RULES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    User,
    Project,
}

impl Origin {
    pub fn key(self) -> &'static str {
        match self {
            Origin::User => "user",
            Origin::Project => "project",
        }
    }
}

/// Problems found while checking, each `path: message`.
struct Check {
    problems: Vec<String>,
}

impl Check {
    fn fail(&mut self, path: &str, message: impl std::fmt::Display) {
        let path = if path.is_empty() { "rule" } else { path };
        self.problems.push(format!("{path}: {message}"));
    }

    /// The object at `path`, refusing keys the schema does not have.
    fn object<'a>(
        &mut self,
        value: &'a Value,
        path: &str,
        keys: &[&str],
    ) -> Option<&'a Map<String, Value>> {
        let Some(map) = value.as_object() else {
            self.fail(path, "Expected an object.");
            return None;
        };
        for key in map.keys() {
            if !keys.contains(&key.as_str()) {
                self.fail(path, format!("Unrecognized key: \"{key}\""));
            }
        }
        Some(map)
    }

    /// A string of `min..=max` characters, counted as the daemon counts them
    /// (UTF-16 units), trimmed first when the schema trims.
    fn string(
        &mut self,
        value: Option<&Value>,
        path: &str,
        trim: bool,
        min: usize,
        max: usize,
    ) -> Option<String> {
        let Some(text) = value.and_then(Value::as_str) else {
            self.fail(path, "Expected a string.");
            return None;
        };
        let text = if trim { js_trim(text) } else { text };
        let length = text.encode_utf16().count();
        if length < min {
            self.fail(path, format!("Must have at least {min} characters."));
            return None;
        }
        if length > max {
            self.fail(path, format!("Must have at most {max} characters."));
            return None;
        }
        Some(text.to_string())
    }

    fn one_of(&mut self, value: Option<&Value>, path: &str, options: &[&str]) {
        if !value
            .and_then(Value::as_str)
            .is_some_and(|v| options.contains(&v))
        {
            self.fail(path, format!("Expected one of: {}.", options.join(", ")));
        }
    }

    fn array<'a>(
        &mut self,
        value: &'a Value,
        path: &str,
        min: usize,
        max: usize,
    ) -> Option<&'a Vec<Value>> {
        let Some(items) = value.as_array() else {
            self.fail(path, "Expected an array.");
            return None;
        };
        if items.len() < min {
            self.fail(path, format!("Must have at least {min} items."));
        }
        if items.len() > max {
            self.fail(path, format!("Must have at most {max} items."));
        }
        Some(items)
    }

    fn primitive(&mut self, value: &Value, path: &str) {
        match value {
            Value::String(text) if text.encode_utf16().count() > 8_192 => {
                self.fail(path, "Must have at most 8192 characters.")
            }
            Value::String(_) | Value::Number(_) | Value::Bool(_) => {}
            _ => self.fail(path, "Expected a string, number or boolean."),
        }
    }

    /// The `operator` and `value` of a value or argument matcher.
    fn operator(&mut self, map: &Map<String, Value>, path: &str) {
        let value_path = format!("{path}.value");
        let value = map.get("value");
        match map.get("operator").and_then(Value::as_str) {
            Some("equals" | "not_equals") => match value {
                Some(Value::Array(items)) => {
                    if items.len() > 256 {
                        self.fail(&value_path, "Must have at most 256 items.");
                    }
                    for item in items {
                        self.primitive(item, &value_path);
                    }
                }
                Some(value) => self.primitive(value, &value_path),
                None => self.fail(&value_path, "Required."),
            },
            Some("in") => match value {
                Some(value) => {
                    if let Some(items) = self.array(value, &value_path, 1, 256) {
                        for item in items {
                            self.primitive(item, &value_path);
                        }
                    }
                }
                None => self.fail(&value_path, "Required."),
            },
            Some("glob") => {
                self.string(value, &value_path, false, 0, 8_192);
            }
            Some("exists") => {
                if !value.is_some_and(Value::is_boolean) {
                    self.fail(&value_path, "Expected true or false.");
                }
            }
            _ => self.fail(
                &format!("{path}.operator"),
                "Expected one of: equals, not_equals, in, glob, exists.",
            ),
        }
    }

    fn target_matcher(&mut self, value: &Value, path: &str) {
        let keys = ["kind", "access", "scope", "root", "pattern"];
        let Some(map) = self.object(value, path, &keys) else {
            return;
        };
        for (key, options) in [
            ("kind", TARGET_KINDS),
            ("access", &["read", "write"]),
            ("scope", &["exact", "tree"]),
            ("root", PATH_ROOTS),
        ] {
            if let Some(value) = map.get(key) {
                self.one_of(Some(value), &format!("{path}.{key}"), options);
            }
        }
        let kind = map.get("kind").and_then(Value::as_str);
        if (map.contains_key("scope") || map.contains_key("root"))
            && kind.is_some_and(|kind| kind != "path")
        {
            self.fail(path, "Path scope and root require a path target matcher.");
        }
        let Some(pattern) = map.get("pattern") else {
            return;
        };
        let pattern_path = format!("{path}.pattern");
        let Some(pattern) = self.string(Some(pattern), &pattern_path, false, 0, 8_192) else {
            return;
        };
        if pattern.contains(['\r', '\n', '\0']) {
            self.fail(&pattern_path, "Target patterns must be a single line.");
        }
        let drive = pattern.as_bytes().get(1) == Some(&b':')
            && pattern.starts_with(|c: char| c.is_ascii_alphabetic());
        if (kind == Some("path") || map.contains_key("root"))
            && (pattern.contains('\\')
                || pattern.starts_with('/')
                || drive
                || pattern.split('/').any(|part| part == ".."))
        {
            self.fail(
                &pattern_path,
                "Path patterns must be root-relative POSIX globs.",
            );
        }
    }

    /// A list of names, trimmed as the daemon stores them.
    fn names(&mut self, map: &mut Map<String, Value>, key: &str) {
        let Some(value) = map.get(key) else {
            return;
        };
        let path = format!("when.{key}");
        let Some(items) = self.array(value, &path, 1, 256) else {
            return;
        };
        let names: Vec<Value> = items
            .iter()
            .enumerate()
            .filter_map(|(ix, item)| {
                self.string(Some(item), &format!("{path}.{ix}"), true, 1, 256)
                    .map(Value::String)
            })
            .collect();
        if names.len() == items.len() {
            map.insert(key.to_string(), Value::Array(names));
        }
    }

    fn filter(&mut self, value: &mut Value) {
        let keys = [
            "toolNames",
            "toolKinds",
            "toolGroups",
            "baseRisks",
            "primaryArgument",
            "primaryTarget",
            "targets",
            "arguments",
        ];
        if self.object(value, "when", &keys).is_none() {
            return;
        }
        let Some(map) = value.as_object_mut() else {
            return;
        };
        self.names(map, "toolNames");
        self.names(map, "toolGroups");
        for (key, options) in [("toolKinds", TOOL_KINDS), ("baseRisks", RISKS)] {
            let Some(value) = map.get(key) else {
                continue;
            };
            let path = format!("when.{key}");
            if let Some(items) = self.array(value, &path, 1, 16) {
                for (ix, item) in items.iter().enumerate() {
                    self.one_of(Some(item), &format!("{path}.{ix}"), options);
                }
            }
        }
        if let Some(matcher) = map.get("primaryArgument") {
            let path = "when.primaryArgument";
            if let Some(matcher) = self.object(matcher, path, &["operator", "value"]) {
                self.operator(matcher, path);
            }
        }
        if let Some(matcher) = map.get("primaryTarget") {
            self.target_matcher(matcher, "when.primaryTarget");
        }
        if let Some(targets) = map.get("targets") {
            let path = "when.targets";
            if let Some(targets) = self.object(targets, path, &["quantifier", "matcher"]) {
                self.one_of(
                    targets.get("quantifier"),
                    "when.targets.quantifier",
                    &["any", "all"],
                );
                match targets.get("matcher") {
                    Some(matcher) => self.target_matcher(matcher, "when.targets.matcher"),
                    None => self.fail("when.targets.matcher", "Required."),
                }
            }
        }
        if let Some(arguments) = map.get("arguments")
            && let Some(items) = self.array(arguments, "when.arguments", 1, 64)
        {
            for (ix, item) in items.iter().enumerate() {
                let path = format!("when.arguments.{ix}");
                let Some(item) = self.object(item, &path, &["path", "operator", "value"]) else {
                    continue;
                };
                let argument = format!("{path}.path");
                if let Some(name) = self.string(item.get("path"), &argument, false, 6, 512)
                    && !is_argument_path(&name)
                {
                    self.fail(&argument, "Expected args.<name> or args.<name>.<name>.");
                }
                self.operator(item, &path);
            }
        }
    }

    /// Checks one rule and rewrites it as the daemon would store it.
    fn rule(&mut self, value: &mut Value) {
        let keys = [
            "id",
            "description",
            "enabled",
            "priority",
            "enforcement",
            "when",
            "decision",
        ];
        if self.object(value, "", &keys).is_none() {
            return;
        }
        let Some(map) = value.as_object_mut() else {
            return;
        };
        if let Some(id) = self.string(map.get("id"), "id", true, 1, 128) {
            if is_identifier(&id) {
                map.insert("id".into(), Value::String(id));
            } else {
                self.fail(
                    "id",
                    "Use lowercase letters, digits, '.', '_' and '-', starting and ending with a \
                     letter or digit.",
                );
            }
        }
        if let Some(description) = map.get("description")
            && let Some(text) = self.string(Some(description), "description", true, 1, 1_024)
        {
            map.insert("description".into(), Value::String(text));
        }
        if !map.get("enabled").is_some_and(Value::is_boolean) {
            self.fail("enabled", "Expected true or false.");
        }
        match map.get("priority").and_then(Value::as_f64) {
            Some(priority) if priority.fract() == 0. && (-1000. ..=1000.).contains(&priority) => {
                map.insert("priority".into(), json!(priority as i64));
            }
            _ => self.fail("priority", "Expected an integer from -1000 to 1000."),
        }
        self.one_of(
            map.get("enforcement"),
            "enforcement",
            &["overridable", "guardrail"],
        );
        self.one_of(
            map.get("decision"),
            "decision",
            &["allow", "prompt", "deny"],
        );
        match map.get_mut("when") {
            Some(when) => self.filter(when),
            None => self.fail("when", "Required."),
        }
        if map.get("enforcement") == Some(&json!("guardrail"))
            && map.get("decision") == Some(&json!("allow"))
        {
            self.fail("decision", "Guardrails may only prompt or deny.");
        }
    }
}

/// JavaScript's `String.prototype.trim`, which also removes U+FEFF.
fn js_trim(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() && c != '\u{85}' || c == '\u{feff}')
}

/// `^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$`
fn is_identifier(id: &str) -> bool {
    let edge = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    id.starts_with(edge)
        && id.ends_with(edge)
        && id.chars().all(|c| edge(c) || matches!(c, '.' | '_' | '-'))
}

/// `^args\.[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*$`
fn is_argument_path(path: &str) -> bool {
    path.strip_prefix("args.").is_some_and(|rest| {
        rest.split('.').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        })
    })
}

fn grants_nerve_root(rule: &Value) -> bool {
    let nerve = |root: &Value| matches!(root.as_str(), Some("nerve_home" | "nerve_data"));
    rule["decision"] == "allow"
        && (nerve(&rule["when"]["primaryTarget"]["root"])
            || nerve(&rule["when"]["targets"]["matcher"]["root"]))
}

/// The rule the editor's JSON describes, as it will be sent, or what is wrong
/// with it: the rule schema, then the overlay it joins (`siblings`, the other
/// rules of the same rule set) and the level's restrictions. `elsewhere` is
/// the number of rules the document holds for other rule sets.
pub fn validate(
    source: &str,
    origin: Origin,
    siblings: &[Value],
    elsewhere: usize,
) -> Result<Value, String> {
    let Ok(mut rule) = serde_json::from_str::<Value>(source) else {
        return Err("Invalid JSON. Check quotes, commas and brackets.".to_string());
    };
    let mut check = Check {
        problems: Vec::new(),
    };
    check.rule(&mut rule);
    if !check.problems.is_empty() {
        return Err(check.problems.join("\n"));
    }
    let index = siblings.len();
    if siblings.iter().any(|other| other["id"] == rule["id"]) {
        check.fail(
            &format!("rules.{index}.id"),
            "Rule IDs must be unique within their owning source.",
        );
    }
    if siblings.iter().any(|other| {
        other["enforcement"] == rule["enforcement"]
            && other["priority"].as_f64() == rule["priority"].as_f64()
    }) {
        check.fail(
            &format!("rules.{index}.priority"),
            "Priorities must be unique within each enforcement class.",
        );
    }
    if index >= MAX_RULES {
        check.fail("rules", "Must have at most 256 items.");
    } else if index + 1 + elsewhere > MAX_RULES {
        check.fail(
            "overlays",
            "Permission overlay documents may contain at most 256 rules.",
        );
    }
    if origin == Origin::Project {
        if rule["enforcement"] == "guardrail" {
            check.fail(
                &format!("rules.{index}.enforcement"),
                "project overlays may contain only overridable rules.",
            );
        }
        if grants_nerve_root(&rule) {
            check.fail(
                &format!("rules.{index}.when"),
                "Project overlays cannot grant broad Nerve-owned root access.",
            );
        }
    }
    if check.problems.is_empty() {
        Ok(rule)
    } else {
        Err(check.problems.join("\n"))
    }
}

/// The JSON a new rule starts from, with an unused ID and priority.
pub fn template(siblings: &[Value]) -> String {
    let mut n = 1;
    while siblings
        .iter()
        .any(|rule| rule["id"] == format!("new-rule-{n}"))
    {
        n += 1;
    }
    let mut priority = 0;
    while siblings.iter().any(|rule| {
        rule["enforcement"] == "overridable" && rule["priority"].as_i64() == Some(priority)
    }) {
        priority += 1;
    }
    pretty(&json!({
        "id": format!("new-rule-{n}"),
        "description": "Describe this override",
        "enabled": true,
        "priority": priority,
        "enforcement": "overridable",
        "when": {
            "toolNames": ["bash"],
            "primaryArgument": { "operator": "equals", "value": "your exact command" },
        },
        "decision": "prompt",
    }))
}

/// Two-space JSON, as `JSON.stringify(value, null, 2)` writes it.
pub fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

fn overlays(configuration: &Value, origin: Origin) -> &[Value] {
    let document = match origin {
        Origin::User => &configuration["userOverlays"],
        Origin::Project => &configuration["projectOverlays"],
    };
    document["overlays"].as_array().map_or(&[], Vec::as_slice)
}

/// The override rules of one rule set at one level.
pub fn overrides_for<'a>(configuration: &'a Value, origin: Origin, rule_set: &str) -> &'a [Value] {
    overlays(configuration, origin)
        .iter()
        .find(|overlay| overlay["ruleSetId"] == rule_set)
        .and_then(|overlay| overlay["rules"].as_array())
        .map_or(&[], Vec::as_slice)
}

/// The rules the level's document holds for other rule sets.
pub fn rules_elsewhere(configuration: &Value, origin: Origin, rule_set: &str) -> usize {
    overlays(configuration, origin)
        .iter()
        .filter(|overlay| overlay["ruleSetId"] != rule_set)
        .filter_map(|overlay| overlay["rules"].as_array())
        .map(Vec::len)
        .sum()
}

fn counted(count: usize, noun: &str) -> String {
    let plural = if count == 1 { "override" } else { "overrides" };
    format!("{count} {noun} {plural}")
}

/// The second line of a rule set's row.
pub fn overlay_summary(configuration: &Value, rule_set: &str) -> String {
    let user = overrides_for(configuration, Origin::User, rule_set).len();
    let project = overrides_for(configuration, Origin::Project, rule_set).len();
    let mut parts = Vec::new();
    if user > 0 {
        parts.push(counted(user, "user"));
    }
    if project > 0 {
        let applied = configuration["projectTrust"]["status"] == "trusted";
        parts.push(format!(
            "{}{}",
            counted(project, "project"),
            if applied { "" } else { " (not applied)" }
        ));
    }
    if parts.is_empty() {
        "No overrides".to_string()
    } else {
        parts.join(" · ")
    }
}

/// The decision in the page's words. An unknown one is shown as written,
/// never as a milder one.
fn decision_label(decision: &Value) -> String {
    match decision.as_str() {
        Some("allow") => "Allow".to_string(),
        Some("prompt") => "Ask".to_string(),
        Some("deny") => "Block".to_string(),
        _ => decision.to_string(),
    }
}

pub fn title(rule: &Value) -> String {
    rule["description"]
        .as_str()
        .or(rule["id"].as_str())
        .unwrap_or_default()
        .to_string()
}

/// `priority 0 · bash · 1 condition · Ask`
pub fn summary(rule: &Value) -> String {
    let tools = match rule["when"]["toolNames"].as_array() {
        Some(names) => names
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        None => "Any tool".to_string(),
    };
    let conditions = rule["when"].as_object().map_or(0, Map::len);
    let noun = if conditions == 1 {
        "condition"
    } else {
        "conditions"
    };
    format!(
        "priority {} · {tools} · {conditions} {noun} · {}",
        rule["priority"],
        decision_label(&rule["decision"])
    )
}

#[cfg(test)]
#[path = "tests/rules.rs"]
mod tests;
