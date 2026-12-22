//! The profile rules the Sub-agents pages read (the web's `profile-groups.ts`,
//! `changeRows` of `profile-changes.ts` and `profile-summary.ts`).

use serde::Deserialize;
use serde_json::{Value, json};

use crate::composer::settings::ThinkingLevel;
use crate::settings::tools::model::{ROWS, settings_summary};

/// An entry of `agentProfiles.list`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub source: String,
    pub trust_state: Option<String>,
    /// `builtin` or `user`: the lower level this copy hides.
    pub shadows: Option<String>,
    /// The file, for user and project profiles.
    pub path: String,
    pub definition: Option<Value>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Diagnostic {
    pub code: String,
    pub path: String,
    pub pointer: String,
}

/// Declaration order is the list's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Project,
    User,
    Builtin,
}

impl Origin {
    pub fn key(self) -> &'static str {
        match self {
            Origin::Project => "project",
            Origin::User => "user",
            Origin::Builtin => "builtin",
        }
    }
}

/// One profile as defined in one origin.
#[derive(Clone, Debug)]
pub struct Row {
    pub origin: Origin,
    pub entry: Entry,
    /// A project copy hides this profile in the open project.
    pub replaced: bool,
}

impl Row {
    /// `origin:name`, the item of its page.
    pub fn id(&self) -> String {
        format!("{}:{}", self.origin.key(), self.entry.name)
    }

    pub fn definition(&self) -> Option<&Value> {
        self.entry.definition.as_ref()
    }

    pub fn label(&self) -> &str {
        self.definition()
            .and_then(|d| d["label"].as_str())
            .unwrap_or(&self.entry.name)
    }

    fn trust(&self) -> Option<&str> {
        self.entry
            .trust_state
            .as_deref()
            .filter(|_| self.origin != Origin::Builtin)
    }

    pub fn waiting(&self) -> bool {
        self.trust() == Some("needs_review")
    }

    pub fn declined(&self) -> bool {
        self.trust() == Some("declined")
    }

    pub fn untrusted(&self) -> bool {
        self.trust().is_some_and(|t| t != "trusted")
    }

    pub fn problem(&self) -> Option<&'static str> {
        if self.definition().is_none() {
            return Some("This file can't be read");
        }
        self.waiting().then_some("Waiting for your review")
    }

    /// The profile can be launched, so it has launch switches.
    pub fn launchable(&self) -> bool {
        self.definition().is_some_and(|d| d["usableBy"] != "lead")
    }

    /// Whether its file starts it on: the default below both layers.
    pub fn enabled_by_default(&self) -> bool {
        self.definition()
            .and_then(|d| d["enabled"].as_bool())
            .unwrap_or(true)
    }
}

/// The sub-agent profiles: the user listing (user and built-in) and the
/// project's. Files that cannot be read are listed too.
pub fn rows(user: &[Entry], project: Option<&[Entry]>) -> Vec<Row> {
    let project: Vec<&Entry> = project
        .into_iter()
        .flatten()
        .filter(|e| e.source == "project")
        .collect();
    let belongs = |entry: &Entry| {
        entry
            .definition
            .as_ref()
            .is_none_or(|d| d["usableBy"] == "subagent" || d["usableBy"] == "both")
    };
    let row = |origin: Origin, entry: &Entry| Row {
        origin,
        entry: entry.clone(),
        replaced: origin != Origin::Project && project.iter().any(|p| p.name == entry.name),
    };
    let of = |origin: Origin| {
        user.iter()
            .filter(move |e| e.source == origin.key() && belongs(e))
            .map(move |e| row(origin, e))
    };
    project
        .iter()
        .filter(|e| belongs(e))
        .map(|e| row(Origin::Project, e))
        .chain(of(Origin::User))
        .chain(of(Origin::Builtin))
        .collect()
}

/// One change a profile makes.
#[derive(Debug, PartialEq)]
pub struct Change {
    /// `model`, `permission`, `compaction`, `instructions`, `tool:<name>` or
    /// `skill:<kind>:<name>`.
    pub key: String,
    pub label: String,
    /// `None` for instructions, which are neither.
    pub required: Option<bool>,
    pub value: Value,
}

fn merge(under: &mut Value, over: &Value) {
    match (under, over) {
        (Value::Object(under), Value::Object(over)) => {
            for (key, value) in over {
                merge(under.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (_, Value::Null) => {}
        (under, over) => *under = over.clone(),
    }
}

/// A field's value across both contributions, and whether it is required.
fn field(definition: &Value, pointer: &str) -> Option<(Value, bool)> {
    let required = definition["requirements"].pointer(pointer);
    let mut value = definition["recommendations"]
        .pointer(pointer)
        .cloned()
        .unwrap_or(Value::Null);
    if let Some(required) = required {
        merge(&mut value, required);
    }
    let set = required.is_some() || definition["recommendations"].pointer(pointer).is_some();
    set.then(|| (value, required.is_some()))
}

/// The names either contribution has under `pointer`, recommended first.
fn names(definition: &Value, pointer: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for part in ["recommendations", "requirements"] {
        if let Some(map) = definition[part].pointer(pointer).and_then(Value::as_object) {
            for name in map.keys() {
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
    }
    names
}

pub fn changes(definition: &Value) -> Vec<Change> {
    let mut out = Vec::new();
    let mut push = |key: String, label: &str, required: Option<bool>, value: Value| {
        out.push(Change {
            key,
            label: label.to_string(),
            required,
            value,
        })
    };
    let (model, reasoning) = (
        field(definition, "/model"),
        field(definition, "/reasoningLevel"),
    );
    if let Some(required) = model.as_ref().or(reasoning.as_ref()).map(|f| f.1) {
        let value = json!({
            "model": model.map(|f| f.0),
            "thinking": reasoning.map(|f| f.0),
        });
        push("model".into(), "Model", Some(required), value);
    }
    for (key, label, pointer) in [
        ("permission", "Permissions", "/permissionRuleSetId"),
        ("compaction", "Compaction", "/compaction"),
    ] {
        if let Some((value, required)) = field(definition, pointer) {
            push(key.into(), label, Some(required), value);
        }
    }
    for kind in ["file", "nerve", "agentBrowser", "browserValet"] {
        for name in names(definition, &format!("/skills/{kind}")) {
            let escaped = name.replace('~', "~0").replace('/', "~1");
            if let Some((value, required)) = field(definition, &format!("/skills/{kind}/{escaped}"))
            {
                push(format!("skill:{kind}:{name}"), &name, Some(required), value);
            }
        }
    }
    for name in names(definition, "/tools") {
        if let Some((value, required)) = field(definition, &format!("/tools/{name}")) {
            let label = ROWS
                .iter()
                .find(|row| row.id == name)
                .map_or(name.as_str(), |row| row.label);
            push(format!("tool:{name}"), label, Some(required), value);
        }
    }
    if let Some(text) = definition["instructions"]
        .as_str()
        .filter(|t| !t.is_empty())
    {
        push("instructions".into(), "Instructions", None, text.into());
    }
    out
}

/// The names the page has for what a change points at.
pub struct Names<'a> {
    pub model: &'a dyn Fn(&str, &str) -> String,
    pub permission: &'a dyn Fn(&str) -> String,
    pub profile: &'a dyn Fn(&str) -> String,
}

/// The value of one change in words ("Supervised", "On · after approval: Coding").
pub fn value_text(change: &Change, names: &Names) -> String {
    let value = &change.value;
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    match change.key.as_str() {
        "model" => {
            let name = match value["model"].as_object() {
                Some(m) => (names.model)(
                    m.get("provider").and_then(Value::as_str).unwrap_or(""),
                    m.get("modelId").and_then(Value::as_str).unwrap_or(""),
                ),
                None => "Default".to_string(),
            };
            match value["thinking"].as_str().and_then(ThinkingLevel::from_key) {
                Some(level) => format!("{name} ({})", level.short_label()),
                None => name,
            }
        }
        "compaction" => {
            if value["auto"] == false {
                return "Off".to_string();
            }
            let trigger = if value["profile"] == "custom" {
                format!("At {}%", value["customTriggerPercent"])
            } else {
                value["profile"]
                    .as_str()
                    .unwrap_or("Use settings")
                    .to_string()
            };
            match value["triggerTokenLimit"].as_f64() {
                Some(limit) => format!("{trigger} · {}k", limit / 1000.),
                None => trigger,
            }
        }
        "permission" => (names.permission)(&text(value)),
        "instructions" => text(value),
        key => {
            let on = |v: bool| if v { "On" } else { "Off" }.to_string();
            let Some(tool) = key.strip_prefix("tool:") else {
                return on(value.as_bool() == Some(true));
            };
            let settings = settings_summary(tool, value, names.profile);
            if tool == "bash" {
                return settings.unwrap_or_default();
            }
            let state = on(value["enabled"] == true);
            match settings {
                Some(settings) => format!("{state} · {settings}"),
                None => state,
            }
        }
    }
}

/// A list row's status line: the first two changes in short, then how many
/// more. Instructions are long text, so they only count.
pub fn summary(changes: &[Change], names: &Names) -> String {
    if changes.is_empty() {
        return "Uses your defaults".to_string();
    }
    let mut parts: Vec<String> = changes
        .iter()
        .filter(|c| c.key != "instructions")
        .take(2)
        .map(|c| {
            let value = value_text(c, names);
            let short = value.split(" · ").next().unwrap_or("");
            format!("{} {short}", c.label)
        })
        .collect();
    let rest = changes.len() - parts.len();
    if rest > 0 {
        let s = if rest == 1 { "" } else { "s" };
        parts.push(format!("{rest} more change{s}"));
    }
    parts.join(" · ")
}

#[cfg(test)]
#[path = "tests/catalog.rs"]
mod tests;
