//! What the General page shows and writes (the logic of the web's
//! `GeneralSettingsPage.svelte`): the value of each row per layer, which
//! rows are set, and the documents a change writes. Pure, over JSON.

use serde_json::{Value, json};

use super::layered::{Layer, Layered, apply_layer_change};
use super::project_page_diffs::canonical_entries;
use crate::composer::settings::{ModelRef, ThinkingLevel, remove_pointer, set_pointer};

/// The profile conversations start with when no layer chooses one.
pub const DEFAULT_AGENT_PROFILE: &str = "coding";

/// One row of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    StartProfile,
    Model,
    Permission,
    Auto,
    Strategy,
    Percent,
    TokenLimit,
    Warm,
    WarmMode,
    Clear,
    ClearMode,
}

impl Field {
    /// The field's place in `agent.json`; the start profile lives in the
    /// conversation defaults, and the model is two settings.
    fn pointers(self) -> &'static [&'static str] {
        match self {
            Field::StartProfile => &["/defaultAgentProfile"],
            Field::Model => &["/model", "/reasoningLevel"],
            Field::Permission => &["/permissionRuleSetId"],
            Field::Auto => &["/compaction/auto"],
            Field::Strategy => &["/compaction/profile"],
            Field::Percent => &["/compaction/customTriggerPercent"],
            Field::TokenLimit => &["/compaction/triggerTokenLimit"],
            Field::Warm => &["/cacheWarming/enabled"],
            Field::WarmMode => &["/cacheWarming/mode"],
            Field::Clear => &["/toolOutputClearing/enabled"],
            Field::ClearMode => &["/toolOutputClearing/mode"],
        }
    }

    pub fn is_preference(self) -> bool {
        self == Field::StartProfile
    }
}

/// The built-in values of the settings the page shows (`defaultSettings`).
fn builtin() -> Value {
    json!({
        "reasoningLevel": "off",
        "permissionRuleSetId": "autonomous",
        "compaction": {
            "auto": true,
            "profile": "balanced",
            "customTriggerPercent": 80,
            "triggerTokenLimit": null,
        },
        "cacheWarming": { "enabled": true, "mode": "streaming" },
        "toolOutputClearing": { "enabled": false, "mode": "balanced" },
    })
}

/// `base` with every setting of the sparse `overrides` on top.
pub fn merge(base: &Value, overrides: &Value) -> Value {
    let mut out = if base.is_object() {
        base.clone()
    } else {
        json!({})
    };
    for (pointer, value) in canonical_entries(overrides) {
        if !pointer.is_empty() {
            set_pointer(&mut out, &pointer, value.clone());
        }
    }
    out
}

/// The overrides without the entries equal to what they inherit (the web's
/// `settingsOverrideView`): those choose nothing.
pub fn normalize(overrides: &Value, inherited: &Value) -> Value {
    let lower = canonical_entries(inherited);
    let mut out = overrides.clone();
    for (pointer, value) in canonical_entries(overrides) {
        // Skill and MCP decisions have their own rules and are not shown here.
        if pointer.starts_with("/skills/") || pointer.starts_with("/mcpServers/") {
            continue;
        }
        if lower.iter().any(|(p, v)| *p == pointer && *v == value) {
            remove_pointer(&mut out, &pointer);
        }
    }
    out
}

/// What applies at one layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    settings: Value,
    pub start_profile: String,
}

impl Values {
    pub fn new(settings: &Value, start_profile: Option<&str>) -> Self {
        Self {
            settings: merge(&builtin(), settings),
            start_profile: start_profile.unwrap_or(DEFAULT_AGENT_PROFILE).to_string(),
        }
    }

    pub fn model(&self) -> Option<ModelRef> {
        let model = self.settings.get("model")?;
        Some(ModelRef {
            provider: model.get("provider")?.as_str()?.to_string(),
            model_id: model.get("modelId")?.as_str()?.to_string(),
        })
    }

    pub fn reasoning(&self) -> ThinkingLevel {
        self.text_at("/reasoningLevel")
            .and_then(ThinkingLevel::from_key)
            .unwrap_or(ThinkingLevel::Off)
    }

    pub fn permission(&self) -> &str {
        self.text_at("/permissionRuleSetId").unwrap_or_default()
    }

    pub fn flag(&self, field: Field) -> bool {
        self.at(field).and_then(Value::as_bool).unwrap_or(false)
    }

    /// A choice row's value.
    pub fn choice(&self, field: Field) -> &str {
        self.at(field).and_then(Value::as_str).unwrap_or_default()
    }

    pub fn percent(&self) -> u64 {
        self.at(Field::Percent)
            .and_then(Value::as_u64)
            .unwrap_or(80)
    }

    pub fn token_limit(&self) -> Option<u64> {
        self.at(Field::TokenLimit).and_then(Value::as_u64)
    }

    fn at(&self, field: Field) -> Option<&Value> {
        self.settings.pointer(field.pointers()[0])
    }

    fn text_at(&self, pointer: &str) -> Option<&str> {
        self.settings.pointer(pointer).and_then(Value::as_str)
    }

    /// A comparable form of one field's value.
    pub fn compare_key(&self, field: Field) -> String {
        match field {
            Field::StartProfile => self.start_profile.clone(),
            Field::Model => format!(
                "{}|{}",
                self.model()
                    .map(|m| format!("{}/{}", m.provider, m.model_id))
                    .unwrap_or_default(),
                self.reasoning().key()
            ),
            _ => self.at(field).unwrap_or(&Value::Null).to_string(),
        }
    }

    /// The values with one field replaced.
    fn with(&self, edit: &Edit) -> Self {
        let mut out = self.clone();
        match edit {
            Edit::StartProfile(name) => out.start_profile = name.clone(),
            Edit::Model { model, level } => {
                if let Some(model) = model {
                    set_pointer(&mut out.settings, "/model", model.to_json());
                }
                set_pointer(&mut out.settings, "/reasoningLevel", level.key().into());
            }
            Edit::Setting(field, value) => {
                set_pointer(&mut out.settings, field.pointers()[0], value.clone());
            }
        }
        out
    }
}

/// A new value for one row.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    StartProfile(String),
    Model {
        model: Option<ModelRef>,
        level: ThinkingLevel,
    },
    /// Any other row, by its value in `agent.json`.
    Setting(Field, Value),
}

impl Edit {
    pub fn field(&self) -> Field {
        match self {
            Edit::StartProfile(_) => Field::StartProfile,
            Edit::Model { .. } => Field::Model,
            Edit::Setting(field, _) => *field,
        }
    }

    fn changes(&self) -> Value {
        let mut out = json!({});
        match self {
            Edit::StartProfile(name) => {
                set_pointer(&mut out, "/defaultAgentProfile", name.clone().into())
            }
            Edit::Model { model, level } => {
                if let Some(model) = model {
                    set_pointer(&mut out, "/model", model.to_json());
                }
                set_pointer(&mut out, "/reasoningLevel", level.key().into());
            }
            Edit::Setting(field, value) => {
                set_pointer(&mut out, field.pointers()[0], value.clone())
            }
        }
        out
    }
}

/// One document write.
#[derive(Clone, Debug, PartialEq)]
pub struct Write {
    pub layer: Layer,
    /// The conversation defaults, not `agent.json`.
    pub preference: bool,
    pub changes: Value,
    pub resets: Vec<String>,
}

impl Write {
    fn set(layer: Layer, edit: &Edit) -> Self {
        Self {
            layer,
            preference: edit.field().is_preference(),
            changes: edit.changes(),
            resets: Vec::new(),
        }
    }

    fn reset(layer: Layer, field: Field) -> Self {
        Self {
            layer,
            preference: field.is_preference(),
            changes: json!({}),
            resets: field
                .pointers()
                .iter()
                .map(|p| format!("/overrides{p}"))
                .collect(),
        }
    }
}

/// One layer's stored choices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stored {
    /// `agent.json` overrides, without the ones that equal what they inherit.
    pub overrides: Value,
    pub start_profile: Option<String>,
}

impl Stored {
    pub fn is_set(&self, field: Field) -> bool {
        match field {
            Field::StartProfile => self.start_profile.is_some(),
            _ => field
                .pointers()
                .iter()
                .any(|p| self.overrides.pointer(p).is_some()),
        }
    }
}

/// Everything the rows are computed from.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub defaults: Values,
    pub user: Values,
    pub user_stored: Stored,
    pub project: Option<ProjectValues>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectValues {
    /// What the project column shows: User's values while locked.
    pub values: Values,
    pub stored: Stored,
    /// The project's settings file is not trusted.
    pub locked: bool,
}

impl Page {
    pub fn values(&self, layer: Layer) -> &Values {
        match (layer, &self.project) {
            (Layer::Project, Some(project)) => &project.values,
            _ => &self.user,
        }
    }

    pub fn locked(&self) -> bool {
        self.project.as_ref().is_some_and(|p| p.locked)
    }

    pub fn is_set(&self, layer: Layer, field: Field) -> bool {
        match layer {
            Layer::User => self.user_stored.is_set(field),
            Layer::Project => self
                .project
                .as_ref()
                .is_some_and(|p| p.stored.is_set(field)),
        }
    }

    fn layered(&self, field: Field) -> Layered<String> {
        Layered {
            builtin_default: self.defaults.compare_key(field),
            user: self
                .is_set(Layer::User, field)
                .then(|| self.user.compare_key(field)),
            // A locked file is not written.
            project: self
                .project
                .as_ref()
                .filter(|p| !p.locked && p.stored.is_set(field))
                .map(|p| p.values.compare_key(field)),
        }
    }

    fn writes(&self, field: Field, layer: Layer, edit: Option<&Edit>) -> Vec<Write> {
        let next = edit.map(|edit| self.values(layer).with(edit).compare_key(field));
        let mut writes = Vec::new();
        apply_layer_change(&self.layered(field), layer, next, |target, choice| {
            writes.push(match (choice, edit) {
                (Some(_), Some(edit)) => Write::set(target, edit),
                _ => Write::reset(target, field),
            });
        });
        writes
    }

    /// Sets a value at a layer. A choice equal to what the layer would
    /// inherit is dropped, and a User change that makes User equal the
    /// project's own choice clears that choice.
    pub fn set(&self, layer: Layer, edit: &Edit) -> Vec<Write> {
        self.writes(edit.field(), layer, Some(edit))
    }

    /// Removes a layer's choice (the ↺).
    pub fn reset(&self, layer: Layer, field: Field) -> Vec<Write> {
        self.writes(field, layer, None)
    }

    /// Whether a shown column passes `test`; a dependent row appears when
    /// either does.
    pub fn anywhere(&self, columns: bool, test: impl Fn(&Values) -> bool) -> bool {
        test(&self.user) || (columns && self.project.as_ref().is_some_and(|p| test(&p.values)))
    }
}

/// Fits the reasoning level to the model when another layer chose it, and
/// reports the unsupported pair one layer chose itself.
pub fn fit_reasoning(values: &mut Values, layers: &[&Value], supported: &[ThinkingLevel]) -> bool {
    let level = values.reasoning();
    if values.model().is_none() || supported.is_empty() || supported.contains(&level) {
        return false;
    }
    let source = |key: &str| layers.iter().rposition(|l| l.get(key).is_some());
    let level_source = source("reasoningLevel");
    if level_source.is_some() && level_source == source("model") {
        return true;
    }
    set_pointer(
        &mut values.settings,
        "/reasoningLevel",
        level.clamp_to(supported).key().into(),
    );
    false
}

/// The choices of a select row: value, label and what it does.
pub type Choices = &'static [(&'static str, &'static str, &'static str)];

pub const COMPACTION_PROFILES: Choices = &[
    (
        "aggressive",
        "Aggressive",
        "Compact at 70% and retain about 10,000 recent tokens",
    ),
    (
        "balanced",
        "Balanced",
        "Compact at 80% and retain about 10,000 recent tokens",
    ),
    (
        "conservative",
        "Conservative",
        "Compact at 90% and retain about 10,000 recent tokens",
    ),
    (
        "custom",
        "Custom",
        "Choose the trigger; retains about 10,000 recent tokens",
    ),
];

pub const CLEARING_MODES: Choices = &[
    (
        "aggressive",
        "Aggressive",
        "Keep about 5,000 tokens of recent output",
    ),
    (
        "balanced",
        "Balanced",
        "Keep about 10,000 tokens of recent output",
    ),
    (
        "conservative",
        "Conservative",
        "Keep about 20,000 tokens of recent output",
    ),
];

pub const WARMING_MODES: Choices = &[
    (
        "streaming",
        "While working",
        "While a tool, command or sub-agent is running",
    ),
    (
        "idle",
        "While working and idle",
        "Also while waiting for you, when it pays off",
    ),
];

/// The token limit is edited in thousands of tokens.
const TOKEN_LIMIT_MIN: u64 = 20;
const TOKEN_LIMIT_MAX: u64 = 10_000;

/// `400k tokens`, or `No limit`.
pub fn token_limit_text(limit: Option<u64>) -> String {
    match limit {
        None => "No limit".to_string(),
        Some(limit) => format!("{}k tokens", limit as f64 / 1000.),
    }
}

/// The input's value in thousands; empty means no limit.
pub fn token_limit_input(limit: Option<u64>) -> String {
    limit.map_or_else(String::new, |limit| (limit as f64 / 1000.).to_string())
}

/// Tokens from an input in thousands: empty is `Some(None)` (no limit),
/// anything out of range `None`.
pub fn parse_token_limit(text: &str) -> Option<Option<u64>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    let thousands: u64 = text.parse().ok()?;
    (TOKEN_LIMIT_MIN..=TOKEN_LIMIT_MAX)
        .contains(&thousands)
        .then_some(Some(thousands * 1000))
}

/// A custom trigger percent from the input.
pub fn parse_percent(text: &str) -> Option<u64> {
    text.trim().parse().ok().filter(|n| (60..=90).contains(n))
}

#[cfg(test)]
#[path = "tests/general.rs"]
mod tests;
