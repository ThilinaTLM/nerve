//! Per-field resolution: manifest default, user, project, profile, conversation; the
//! nearest layer that sets a field wins. Port of `contracts/src/domains/extensions`.

use nerve_compat::json::WholeNumber as _;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use nerve_compat::number::to_js_string;
use nerve_contracts::{ExtensionEntry, SettingsSchema, ThinkingLevel};
use serde_json::{Map, Value, json};

pub type Settings = Map<String, Value>;
pub type Migration = Arc<dyn Fn(Settings) -> Result<Settings, String> + Send + Sync>;

/// What an extension declares about its settings.
#[derive(Clone)]
pub struct Definition {
    pub id: String,
    pub settings_version: u64,
    /// Default of the implicit `enabled` switch.
    pub enabled_by_default: bool,
    pub settings: SettingsSchema,
    /// `migrations[n]` converts version n-1 settings to version n.
    pub migrations: BTreeMap<u64, Migration>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerName {
    User,
    Project,
    Profile,
    Conversation,
}

impl LayerName {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Project => "project",
            Self::Profile => "profile",
            Self::Conversation => "conversation",
        }
    }

    /// The field scope a layer writes at.
    fn scope(self) -> &'static str {
        match self {
            Self::Profile => "conversation",
            other => other.as_str(),
        }
    }
}

/// One source of entries, lowest precedence first; a requirement layer comes last.
pub struct Layer<'a> {
    pub layer: LayerName,
    pub profile: Option<&'a str>,
    /// Requirements win over everything and cannot be edited below.
    pub locked: bool,
    pub entries: &'a IndexMap<String, ExtensionEntry>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ValueSource {
    /// `None` is the manifest default.
    pub layer: Option<LayerName>,
    pub profile: Option<String>,
    pub locked: bool,
}

impl ValueSource {
    pub fn to_json(&self) -> Value {
        let mut out = Map::new();
        out.insert(
            "layer".into(),
            self.layer.map_or("default", LayerName::as_str).into(),
        );
        if let Some(profile) = &self.profile {
            out.insert("profile".into(), profile.clone().into());
        }
        if self.locked {
            out.insert("locked".into(), true.into());
        }
        Value::Object(out)
    }
}

/// A problem with stored settings. All are warnings except `file-unavailable`.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsDiagnostic {
    pub error: bool,
    pub code: &'static str,
    /// Absent for diagnostics about a whole file.
    pub extension_id: Option<String>,
    pub layer: LayerName,
    pub field: Option<String>,
    pub message: String,
}

impl SettingsDiagnostic {
    pub fn to_json(&self) -> Value {
        let mut out = Map::new();
        out.insert(
            "level".into(),
            if self.error { "error" } else { "warning" }.into(),
        );
        out.insert("code".into(), self.code.into());
        if let Some(id) = &self.extension_id {
            out.insert("extensionId".into(), id.clone().into());
        }
        out.insert("layer".into(), self.layer.as_str().into());
        if let Some(field) = &self.field {
            out.insert("field".into(), field.clone().into());
        }
        out.insert("message".into(), self.message.clone().into());
        Value::Object(out)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedField {
    /// `None` is JavaScript's `undefined`.
    pub value: Option<Value>,
    pub source: ValueSource,
    /// False when `visibleWhen` hides it: the value is kept but ignored.
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedExtension {
    pub id: String,
    pub enabled: bool,
    pub enabled_source: ValueSource,
    pub fields: IndexMap<String, ResolvedField>,
    /// Layers whose entry is newer than this code understands.
    pub read_only_layers: Vec<LayerName>,
}

impl ResolvedExtension {
    /// The value of a field that is visible.
    pub fn value(&self, key: &str) -> Option<&Value> {
        self.fields
            .get(key)
            .filter(|field| field.visible)
            .and_then(|field| field.value.as_ref())
    }
}

/// An entry of an extension that is not registered: kept, never dropped.
#[derive(Debug, Clone, PartialEq)]
pub struct UnknownEntry {
    pub layer: LayerName,
    pub id: String,
    pub entry: ExtensionEntry,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resolution {
    pub extensions: IndexMap<String, ResolvedExtension>,
    pub unknown: Vec<UnknownEntry>,
    pub diagnostics: Vec<SettingsDiagnostic>,
}

impl Resolution {
    /// The JSON shape of the TypeScript `ExtensionResolution`, for tool targets.
    pub fn to_json(&self) -> Value {
        let extensions: Map<String, Value> = self
            .extensions
            .iter()
            .map(|(id, extension)| {
                let fields: Map<String, Value> = extension
                    .fields
                    .iter()
                    .map(|(key, field)| {
                        let mut out = Map::new();
                        if let Some(value) = &field.value {
                            out.insert("value".into(), value.clone());
                        }
                        out.insert("source".into(), field.source.to_json());
                        out.insert("visible".into(), field.visible.into());
                        (key.clone(), Value::Object(out))
                    })
                    .collect();
                let read_only: Vec<&str> = extension
                    .read_only_layers
                    .iter()
                    .map(|layer| layer.as_str())
                    .collect();
                let value = json!({
                    "id": extension.id,
                    "enabled": {"value": extension.enabled, "source": extension.enabled_source.to_json()},
                    "fields": fields,
                    "readOnlyLayers": read_only,
                });
                (id.clone(), value)
            })
            .collect();
        let unknown: Vec<Value> = self
            .unknown
            .iter()
            .map(|entry| json!({"layer": entry.layer.as_str(), "id": entry.id, "entry": entry.entry}))
            .collect();
        let diagnostics: Vec<Value> = self
            .diagnostics
            .iter()
            .map(SettingsDiagnostic::to_json)
            .collect();
        json!({"extensions": extensions, "unknown": unknown, "diagnostics": diagnostics})
    }
}

/// The result of bringing one stored entry to the extension's settings version.
#[derive(Debug, Clone, PartialEq)]
pub enum EntryUpgrade {
    /// Current, possibly after migration.
    Current(ExtensionEntry),
    /// Written by newer code: read-only, never overwritten.
    Newer {
        known: u64,
    },
    Failed(String),
}

pub fn upgrade_entry(definition: &Definition, entry: &ExtensionEntry) -> EntryUpgrade {
    let known = definition.settings_version;
    if entry.version > known {
        return EntryUpgrade::Newer { known };
    }
    if entry.version == known {
        return EntryUpgrade::Current(entry.clone());
    }
    let mut settings = entry.settings.clone();
    for next in entry.version + 1..=known {
        let Some(migrate) = definition.migrations.get(&next) else {
            return EntryUpgrade::Failed(format!(
                "No migration from settings version {} to {next}.",
                next - 1
            ));
        };
        if let Some(current) = settings.take() {
            match migrate(current) {
                Ok(migrated) => settings = Some(migrated),
                Err(message) => return EntryUpgrade::Failed(message),
            }
        }
    }
    EntryUpgrade::Current(ExtensionEntry {
        version: known,
        enabled: entry.enabled,
        settings,
    })
}

/// One invalid or unknown setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingIssue {
    /// `unknown-field` or `invalid-value`.
    pub code: &'static str,
    pub field: String,
    pub message: String,
}

fn trimmed_non_empty(value: &Value, message: &str) -> Result<Value, String> {
    value
        .as_str()
        .map(nerve_compat::text::trim)
        .filter(|text| !text.is_empty())
        .map(|text| Value::from(text.to_owned()))
        .ok_or_else(|| message.to_owned())
}

/// A server URL: HTTP(S), no credentials, query or fragment; a trailing slash is added.
fn normalize_server_url(value: &str) -> Option<String> {
    let mut url = url::Url::parse(nerve_compat::text::trim(value)).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some_and(|query| !query.is_empty())
        || url.fragment().is_some_and(|fragment| !fragment.is_empty())
    {
        return None;
    }
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    Some(url.to_string())
}

fn model_selection(value: &Value, with_reasoning: bool) -> Option<Value> {
    let object = value.as_object()?;
    let text = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
    };
    let mut out = Map::new();
    out.insert("provider".into(), text("provider")?.into());
    out.insert("modelId".into(), text("modelId")?.into());
    for (key, level) in object {
        match key.as_str() {
            "provider" | "modelId" => {}
            "reasoningLevel" if with_reasoning => {
                level.as_str()?.parse::<ThinkingLevel>().ok()?;
                out.insert(key.clone(), level.clone());
            }
            _ => return None,
        }
    }
    Some(Value::Object(out))
}

fn is_rule_set_id(value: &str) -> bool {
    let value = nerve_compat::text::trim(value);
    let inner = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    !value.is_empty()
        && value.len() <= 128
        && value.starts_with(inner)
        && value.ends_with(inner)
        && value.chars().all(|c| inner(c) || "._-".contains(c))
}

/// `field` is the JSON of a `SettingField`.
pub fn validate_field(field: &Value, value: &Value) -> Result<Value, String> {
    let fail = |message: &str| Err(message.to_owned());
    match field["type"].as_str().unwrap_or_default() {
        "boolean" if value.is_boolean() => Ok(value.clone()),
        "boolean" => fail("Expected true or false."),
        "string" => {
            let Some(text) = value.as_str() else {
                return fail("Expected text.");
            };
            let text = nerve_compat::text::trim(text);
            if let Some(max) = field["maxLength"].whole_u64()
                && nerve_compat::utf16::len(text) as u64 > max
            {
                return Err(format!("At most {max} characters."));
            }
            if field["format"] == "url" {
                return match normalize_server_url(text) {
                    Some(url) => Ok(url.into()),
                    None => fail(
                        "Use an HTTP(S) URL without credentials, query parameters, or fragments.",
                    ),
                };
            }
            Ok(text.into())
        }
        "number" => {
            let Some(number) = value.as_f64().filter(|n| n.is_finite()) else {
                return fail("Expected a number.");
            };
            if let Some(min) = field["min"].as_f64()
                && number < min
            {
                return Err(format!("At least {}.", to_js_string(min)));
            }
            if let Some(max) = field["max"].as_f64()
                && number > max
            {
                return Err(format!("At most {}.", to_js_string(max)));
            }
            Ok(value.clone())
        }
        "enum" => {
            let offered = value.is_string()
                && field["options"]
                    .as_array()
                    .is_some_and(|options| options.iter().any(|option| &option["value"] == value));
            if offered {
                Ok(value.clone())
            } else {
                fail("Not one of the offered options.")
            }
        }
        "account" => trimmed_non_empty(value, "Expected an account id."),
        "model" => {
            let Some(selection) = model_selection(value, true) else {
                return fail("Expected a model selection.");
            };
            if selection.get("reasoningLevel").is_some()
                && field["reasoning"].as_bool() != Some(true)
            {
                return fail("This model setting has no reasoning level.");
            }
            Ok(selection)
        }
        "imageModel" => model_selection(value, false)
            .ok_or_else(|| "Expected an image model selection.".to_owned()),
        "agentProfile" => trimmed_non_empty(value, "Expected an agent profile name."),
        "permissionRuleSet" if value.as_str().is_some_and(is_rule_set_id) => Ok(value.clone()),
        "permissionRuleSet" => fail("Expected a permission rule set id."),
        _ => fail("Unknown setting."),
    }
}

/// The valid values of stored settings, normalized, and what was wrong.
pub fn validate_settings(
    fields: &IndexMap<String, Value>,
    input: Option<&Settings>,
) -> (Settings, Vec<SettingIssue>) {
    let mut values = Map::new();
    let mut issues = Vec::new();
    for (key, raw) in input.into_iter().flatten() {
        let Some(field) = fields.get(key) else {
            issues.push(SettingIssue {
                code: "unknown-field",
                field: key.clone(),
                message: "Unknown setting.".into(),
            });
            continue;
        };
        match validate_field(field, raw) {
            Ok(value) => {
                values.insert(key.clone(), value);
            }
            Err(message) => issues.push(SettingIssue {
                code: "invalid-value",
                field: key.clone(),
                message,
            }),
        }
    }
    (values, issues)
}

/// The fields of a schema as JSON, which carries what every field type shares.
pub fn schema_fields(schema: &SettingsSchema) -> IndexMap<String, Value> {
    schema
        .fields
        .iter()
        .map(|(key, field)| {
            (
                key.clone(),
                serde_json::to_value(field).unwrap_or(Value::Null),
            )
        })
        .collect()
}

/// Whether a field may be set at a scope (all three unless the field narrows them).
pub fn field_allows_scope(field: &Value, scope: &str) -> bool {
    match field["scopes"].as_array() {
        Some(scopes) => scopes.iter().any(|value| value == scope),
        None => matches!(scope, "user" | "project" | "conversation"),
    }
}

pub fn resolve_extensions(definitions: &[Definition], layers: &[Layer<'_>]) -> Resolution {
    let mut result = Resolution::default();
    let known: HashSet<&str> = definitions.iter().map(|d| d.id.as_str()).collect();
    for layer in layers {
        for (id, entry) in layer.entries {
            if known.contains(id.as_str()) {
                continue;
            }
            result.unknown.push(UnknownEntry {
                layer: layer.layer,
                id: id.clone(),
                entry: entry.clone(),
            });
            result.diagnostics.push(SettingsDiagnostic {
                error: false,
                code: "unknown-extension",
                extension_id: Some(id.clone()),
                layer: layer.layer,
                field: None,
                message: format!("Settings for unknown extension \"{id}\" are kept but not used."),
            });
        }
    }
    for definition in definitions {
        let schema = schema_fields(&definition.settings);
        let mut resolved = ResolvedExtension {
            id: definition.id.clone(),
            enabled: definition.enabled_by_default,
            enabled_source: ValueSource::default(),
            fields: schema
                .iter()
                .map(|(key, field)| {
                    let field = ResolvedField {
                        value: field.get("default").cloned(),
                        source: ValueSource::default(),
                        visible: true,
                    };
                    (key.clone(), field)
                })
                .collect(),
            read_only_layers: Vec::new(),
        };
        for layer in layers {
            let Some(stored) = layer.entries.get(&definition.id) else {
                continue;
            };
            let source = ValueSource {
                layer: Some(layer.layer),
                profile: layer.profile.map(str::to_owned),
                locked: layer.locked,
            };
            let warning = |code, field: Option<String>, message| SettingsDiagnostic {
                error: false,
                code,
                extension_id: Some(definition.id.clone()),
                layer: layer.layer,
                field,
                message,
            };
            let entry = match upgrade_entry(definition, stored) {
                EntryUpgrade::Current(entry) => entry,
                EntryUpgrade::Newer { known } => {
                    resolved.read_only_layers.push(layer.layer);
                    result.diagnostics.push(warning(
                        "newer-version",
                        None,
                        format!(
                            "Settings were saved by a newer version ({} > {known}); they are read-only and ignored.",
                            stored.version
                        ),
                    ));
                    continue;
                }
                EntryUpgrade::Failed(message) => {
                    result
                        .diagnostics
                        .push(warning("upgrade-failed", None, message));
                    continue;
                }
            };
            if let Some(enabled) = entry.enabled {
                resolved.enabled = enabled;
                resolved.enabled_source = source.clone();
            }
            let (values, issues) = validate_settings(&schema, entry.settings.as_ref());
            for issue in &issues {
                result.diagnostics.push(warning(
                    issue.code,
                    Some(issue.field.clone()),
                    issue.message.clone(),
                ));
            }
            for (key, value) in values {
                let field = &schema[&key];
                if !field_allows_scope(field, layer.layer.scope()) {
                    let label = field["label"].as_str().unwrap_or_default();
                    result.diagnostics.push(warning(
                        "scope-not-allowed",
                        Some(key.clone()),
                        format!(
                            "\"{label}\" cannot be set at {} scope.",
                            layer.layer.as_str()
                        ),
                    ));
                    continue;
                }
                let resolved_field = ResolvedField {
                    value: Some(value),
                    source: source.clone(),
                    visible: true,
                };
                resolved.fields.insert(key, resolved_field);
            }
        }
        for (key, field) in &schema {
            let rule = &field["visibleWhen"];
            if rule.is_object() {
                let controlling = rule["field"]
                    .as_str()
                    .and_then(|name| resolved.fields.get(name))
                    .and_then(|field| field.value.as_ref());
                let visible = controlling.is_some_and(|value| js_equals(value, &rule["equals"]));
                if let Some(field) = resolved.fields.get_mut(key) {
                    field.visible = visible;
                }
            }
        }
        result.extensions.insert(definition.id.clone(), resolved);
    }
    result
}

/// `===` on JSON scalars.
fn js_equals(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => a == b,
        _ => !a.is_object() && !a.is_array() && a == b,
    }
}

#[cfg(test)]
#[path = "tests/resolve.rs"]
mod tests;
