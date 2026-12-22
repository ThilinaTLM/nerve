//! What a profile changes and how a change is written (the web's
//! `profile-changes.ts`).

use serde_json::{Map, Value, json};

use crate::settings::tools::model::ROWS;

/// `AGENT_PROFILE_NAME_MAX_LENGTH`.
pub const NAME_MAX: usize = 32;
const SKILL_KINDS: [&str; 4] = ["file", "nerve", "agentBrowser", "browserValet"];
const RECOMMENDATIONS: &str = "recommendations";
const REQUIREMENTS: &str = "requirements";
const CONTRIBUTIONS: [&str; 2] = [RECOMMENDATIONS, REQUIREMENTS];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The profile does not change it.
    Settings,
    Recommend,
    Require,
}

impl Mode {
    fn key(self) -> &'static str {
        match self {
            Mode::Settings => "settings",
            Mode::Recommend => "recommend",
            Mode::Require => "require",
        }
    }

    fn parse(value: &Value) -> Option<Mode> {
        [Mode::Settings, Mode::Recommend, Mode::Require]
            .into_iter()
            .find(|m| value == m.key())
    }

    fn section(self) -> &'static str {
        if self == Mode::Require {
            REQUIREMENTS
        } else {
            RECOMMENDATIONS
        }
    }
}

/// One change a profile makes.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// `model`, `permission`, `compaction`, `instructions`, `tool:<name>` or
    /// `skill:<kind>:<name>`.
    pub key: String,
    pub label: String,
    /// `None` for instructions, which are neither.
    pub mode: Option<Mode>,
    /// Both contributions have something for it.
    pub mixed: bool,
    pub value: Value,
}

impl Change {
    /// The row's name: a tool by its label.
    pub fn title(&self) -> &str {
        match self.key.strip_prefix("tool:") {
            Some(name) => tool_title(name).unwrap_or(&self.label),
            None => &self.label,
        }
    }
}

fn tool_title(name: &str) -> Option<&'static str> {
    ROWS.iter().find(|r| r.id == name).map(|r| r.label)
}

/// An edit in progress.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub key: String,
    pub mode: Mode,
    /// `Null` for no value yet.
    pub value: Value,
}

impl From<&Change> for Draft {
    fn from(change: &Change) -> Self {
        Draft {
            key: change.key.clone(),
            mode: change.mode.unwrap_or(Mode::Recommend),
            value: change.value.clone(),
        }
    }
}

fn merge(under: &mut Value, over: &Value) {
    match (under, over) {
        (Value::Object(under), Value::Object(over)) => {
            for (key, value) in over {
                merge(under.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (under, over) => *under = over.clone(),
    }
}

struct Field {
    value: Value,
    mode: Mode,
    mixed: bool,
}

/// A setting across both contributions, addressed by its keys.
fn field(definition: &Value, path: &[&str]) -> Option<Field> {
    let at = |part: &str| {
        path.iter()
            .try_fold(&definition[part], |value, key| value.get(key))
    };
    let (lower, upper) = (at(RECOMMENDATIONS), at(REQUIREMENTS));
    let mut value = lower.cloned().unwrap_or(Value::Null);
    if let Some(upper) = upper {
        merge(&mut value, upper);
    }
    (lower.is_some() || upper.is_some()).then_some(Field {
        value,
        mode: if upper.is_some() {
            Mode::Require
        } else {
            Mode::Recommend
        },
        mixed: lower.is_some() && upper.is_some(),
    })
}

/// The names either contribution has under `path`, recommended first.
fn names(definition: &Value, path: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for part in CONTRIBUTIONS {
        let map = path
            .iter()
            .try_fold(&definition[part], |value, key| value.get(key))
            .and_then(Value::as_object);
        for name in map.into_iter().flat_map(Map::keys) {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    names
}

pub fn changes(definition: &Value) -> Vec<Change> {
    let mut out = Vec::new();
    let mut push = |key: String, label: &str, field: Field| {
        out.push(Change {
            key,
            label: label.to_string(),
            mode: Some(field.mode),
            mixed: field.mixed,
            value: field.value,
        })
    };
    let model = field(definition, &["model"]);
    let thinking = field(definition, &["reasoningLevel"]);
    if model.is_some() || thinking.is_some() {
        let mode_of = |f: &Option<Field>| f.as_ref().map_or(Mode::Settings, |f| f.mode);
        let (model_mode, thinking_mode) = (mode_of(&model), mode_of(&thinking));
        let mode = if model.is_some() {
            model_mode
        } else {
            thinking_mode
        };
        let value = json!({
            "model": model.map(|f| f.value),
            "thinking": thinking.map(|f| f.value),
            "modelMode": model_mode.key(),
            "thinkingMode": thinking_mode.key(),
        });
        push(
            "model".into(),
            "Model",
            Field {
                value,
                mode,
                mixed: model_mode != thinking_mode,
            },
        );
    }
    for (key, label, setting) in [
        ("permission", "Permissions", "permissionRuleSetId"),
        ("compaction", "Compaction", "compaction"),
    ] {
        if let Some(found) = field(definition, &[setting]) {
            push(key.into(), label, found);
        }
    }
    for kind in SKILL_KINDS {
        for name in names(definition, &["skills", kind]) {
            if let Some(found) = field(definition, &["skills", kind, &name]) {
                push(format!("skill:{kind}:{name}"), &name, found);
            }
        }
    }
    for name in names(definition, &["tools"]) {
        if let Some(found) = field(definition, &["tools", &name]) {
            push(format!("tool:{name}"), &name, found);
        }
    }
    if let Some(text) = definition["instructions"]
        .as_str()
        .filter(|t| !t.is_empty())
    {
        out.push(Change {
            key: "instructions".into(),
            label: "Instructions".into(),
            mode: None,
            mixed: false,
            value: text.into(),
        });
    }
    out
}

fn object(value: &mut Value) -> &mut Map<String, Value> {
    if !value.is_object() {
        *value = json!({});
    }
    value.as_object_mut().expect("just made an object")
}

fn child<'a>(map: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
    object(map.entry(key).or_insert(Value::Null))
}

/// Removes `name` under `path` of both contributions.
fn remove(definition: &mut Value, path: &[&str], name: &str) {
    for part in CONTRIBUTIONS {
        let mut at = definition.get_mut(part);
        for key in path {
            at = at.and_then(|v| v.get_mut(*key));
        }
        if let Some(map) = at.and_then(Value::as_object_mut) {
            map.remove(name);
        }
    }
}

/// Moves a setting between the contributions; "Use settings" removes it from
/// both and never writes inherited values.
fn write(definition: &mut Value, setting: &str, value: &Value, mode: Mode) -> Result<(), String> {
    remove(definition, &[], setting);
    if mode == Mode::Settings {
        return Ok(());
    }
    if value.is_null() {
        return Err(format!("Choose a value for {setting}, or use settings."));
    }
    child(object(definition), mode.section()).insert(setting.into(), value.clone());
    Ok(())
}

/// The definition with the change applied.
pub fn apply(definition: &Value, change: &Draft) -> Result<Value, String> {
    let mut next = definition.clone();
    if change.key == "instructions" {
        let text = match change.mode {
            Mode::Settings => "",
            _ => change.value.as_str().unwrap_or(""),
        };
        next["instructions"] = text.into();
    } else if let Some(skill) = change.key.strip_prefix("skill:") {
        let (kind, name) = skill.split_once(':').unwrap_or((skill, ""));
        remove(&mut next, &["skills", kind], name);
        if change.mode != Mode::Settings {
            let section = child(object(&mut next), change.mode.section());
            let bucket = child(child(section, "skills"), kind);
            bucket.insert(name.into(), (change.value == true).into());
        }
    } else if change.key == "model" {
        let value = &change.value;
        let mode_of = |key: &str| Mode::parse(&value[key]).unwrap_or(change.mode);
        write(&mut next, "model", &value["model"], mode_of("modelMode"))?;
        write(
            &mut next,
            "reasoningLevel",
            &value["thinking"],
            mode_of("thinkingMode"),
        )?;
    } else if let Some(name) = change.key.strip_prefix("tool:") {
        remove(&mut next, &["tools"], name);
        if change.mode != Mode::Settings {
            let section = child(object(&mut next), change.mode.section());
            child(section, "tools").insert(name.into(), change.value.clone());
        }
    } else {
        let setting = match change.key.as_str() {
            "permission" => "permissionRuleSetId",
            other => other,
        };
        write(&mut next, setting, &change.value, change.mode)?;
    }
    Ok(next)
}

/// A single policy choice unifies model and reasoning, keeping absent ones
/// absent.
pub fn with_mode(change: &Draft, mode: Mode) -> Draft {
    let mut next = Draft {
        mode,
        ..change.clone()
    };
    if change.key == "model" {
        let of = |present: bool| if present { mode } else { Mode::Settings };
        let model = !next.value["model"].is_null();
        let thinking = !next.value["thinking"].is_null();
        let value = object(&mut next.value);
        value.insert("modelMode".into(), of(model).key().into());
        value.insert("thinkingMode".into(), of(thinking).key().into());
    }
    next
}

pub fn normalize_name(name: &str) -> String {
    let mut out = String::new();
    let mut separator = false;
    for c in name.to_lowercase().chars() {
        if c.is_whitespace() || c == '_' {
            if !separator {
                out.push('-');
            }
            separator = true;
            continue;
        }
        separator = false;
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' {
            out.push(c);
        }
    }
    out.truncate(NAME_MAX);
    out
}

/// `base`, or `base-2`, `base-3`… (within the length limit) when taken.
pub fn unique_name(base: &str, taken: &[String]) -> String {
    let taken = |name: &str| taken.iter().any(|t| t == name);
    if !taken(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| {
            let suffix = format!("-{n}");
            let end = base.len().min(NAME_MAX - suffix.len());
            format!("{}{suffix}", base[..end].trim_end_matches('-'))
        })
        .find(|name| !taken(name))
        .expect("an unused number")
}

/// A free ID made from `label`, or from `fallback` when the label has no
/// usable characters.
pub fn id_from_label(label: &str, fallback: &str, taken: &[String]) -> String {
    let slug = normalize_name(label)
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    unique_name(if slug.is_empty() { fallback } else { &slug }, taken)
}

/// Why `name` cannot be a new profile's ID.
pub fn id_problem(name: &str, taken: &[String]) -> Option<String> {
    let slug = !name.is_empty()
        && name.len() <= NAME_MAX
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        });
    if !slug {
        return Some(format!(
            "Use lowercase letters and digits, words joined by single hyphens, at most \
             {NAME_MAX} characters."
        ));
    }
    taken
        .iter()
        .any(|t| t == name)
        .then(|| format!("Another profile uses the ID {name}."))
}

pub fn duplicate_name(name: &str) -> String {
    let end = name.len().min(NAME_MAX - 5);
    format!("{}-copy", name[..end].trim_end_matches('-'))
}

/// A tool or skill "Add a change" offers.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub key: String,
    pub label: String,
    /// Its current on/off state; `None` for tools without a switch (bash).
    pub default_on: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AddItem {
    pub key: String,
    pub label: String,
    /// What choosing it writes; `None` opens its editor.
    pub turns_to: Option<bool>,
}

/// Every setting the profile can change and does not yet, by group.
pub fn addable(
    changes: &[Change],
    tools: Vec<Candidate>,
    skills: Vec<Candidate>,
) -> Vec<(&'static str, Vec<AddItem>)> {
    let basics = [
        ("model", "Model"),
        ("permission", "Permissions"),
        ("compaction", "Compaction"),
        ("instructions", "Instructions"),
    ]
    .map(|(key, label)| Candidate {
        key: key.into(),
        label: label.into(),
        default_on: None,
    });
    [
        ("Basics", basics.to_vec()),
        ("Tools", tools),
        ("Skills", skills),
    ]
    .into_iter()
    .map(|(group, items)| {
        let items: Vec<AddItem> = items
            .into_iter()
            .filter(|item| !changes.iter().any(|c| c.key == item.key))
            .map(|item| AddItem {
                turns_to: item.default_on.map(|on| !on),
                key: item.key,
                label: item.label,
            })
            .collect();
        (group, items)
    })
    .filter(|(_, items)| !items.is_empty())
    .collect()
}

/// The card sections in their order; empty ones are left out.
pub fn sections(changes: &[Change]) -> Vec<(&'static str, Vec<&Change>)> {
    let section = |key: &str| match key.split_once(':') {
        Some(("tool", _)) => "Tools",
        Some(("skill", _)) => "Skills",
        _ => "Basics",
    };
    ["Basics", "Tools", "Skills"]
        .into_iter()
        .map(|label| {
            let rows = changes
                .iter()
                .filter(|c| section(&c.key) == label)
                .collect::<Vec<_>>();
            (label, rows)
        })
        .filter(|(_, rows)| !rows.is_empty())
        .collect()
}

#[cfg(test)]
#[path = "tests/changes.rs"]
mod tests;
