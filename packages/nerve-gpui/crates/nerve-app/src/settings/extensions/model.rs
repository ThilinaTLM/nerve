//! `extensions.get` and `accounts.list` as the page reads them. Stored
//! settings stay raw JSON: a save sends every stored key back, the ones this
//! client does not know included.

use serde::Deserialize;
use serde_json::{Map, Value};

/// A JSON object read as typed entries, in the order it was written.
fn entries<T: serde::de::DeserializeOwned>(map: &Map<String, Value>) -> Vec<(String, T)> {
    map.iter()
        .filter_map(|(key, value)| Some((key.clone(), T::deserialize(value).ok()?)))
        .collect()
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ExtensionsView {
    pub extensions: Vec<Extension>,
    pub file: SettingsFile,
    pub diagnostics: Vec<Diagnostic>,
    pub catalog: Vec<CatalogEntry>,
    pub image_models: Vec<ImageModel>,
}

impl ExtensionsView {
    pub fn extension(&self, id: &str) -> Option<&Extension> {
        self.extensions.iter().find(|e| e.metadata.id == id)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsFile {
    pub status: String,
    pub revision: u64,
    pub digest: String,
    /// Project files only.
    pub trust_state: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Diagnostic {
    pub code: String,
    pub level: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ImageModel {
    pub provider: String,
    pub model_id: String,
    pub label: String,
    pub ready: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Extension {
    pub metadata: Metadata,
    pub settings_schema: SettingsSchema,
    pub account_kinds: Vec<AccountKind>,
    pub uses: Vec<PlatformUse>,
    pub enabled: Enabled,
    /// Resolved fields by key.
    pub fields: Map<String, Value>,
    /// This level's own entry, or none.
    pub stored: Option<Stored>,
    pub read_only: bool,
    /// Per `quick_script` namespace, in declared order.
    pub availability: Map<String, Value>,
    pub tool_availability: Map<String, Value>,
}

impl Extension {
    pub fn resolved(&self, key: &str) -> Option<Resolved> {
        Resolved::deserialize(self.fields.get(key)?).ok()
    }

    pub fn value(&self, key: &str) -> Option<&Value> {
        self.fields.get(key)?.get("value").filter(|v| !v.is_null())
    }

    pub fn field(&self, key: &str) -> Option<Field> {
        Field::deserialize(self.settings_schema.fields.get(key)?).ok()
    }

    /// The schema's fields in declared order.
    pub fn schema_fields(&self) -> Vec<(String, Field)> {
        entries(&self.settings_schema.fields)
    }

    pub fn stored_setting(&self, key: &str) -> Option<&Value> {
        self.stored.as_ref()?.settings.get(key)
    }

    pub fn availability(&self, namespace: &str) -> Option<Availability> {
        Availability::deserialize(self.availability.get(namespace)?).ok()
    }

    pub fn tool_availability(&self, tool: &str) -> Option<Availability> {
        Availability::deserialize(self.tool_availability.get(tool)?).ok()
    }

    pub fn namespaces_available(&self) -> Vec<(String, Availability)> {
        entries(&self.availability)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Metadata {
    pub id: String,
    pub name: String,
    pub description: String,
    /// A lucide name, or an image of the extension.
    pub icon: Value,
    pub source: String,
    pub enabled_by_default: bool,
    pub contributes: Contributes,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Contributes {
    pub namespaces: Vec<Namespace>,
    pub tools: Vec<Tool>,
    pub skills: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Namespace {
    pub id: String,
    pub label: Option<String>,
    pub summary: Option<String>,
    pub helper: bool,
    pub requires_account: Option<String>,
    /// One settings key, or several.
    pub enabled_by: Value,
}

impl Namespace {
    pub fn enabled_by_keys(&self) -> Vec<&str> {
        match &self.enabled_by {
            Value::String(key) => vec![key],
            Value::Array(keys) => keys.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Tool {
    pub name: String,
    pub label: String,
    pub description: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SettingsSchema {
    pub sections: Vec<SchemaSection>,
    pub fields: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SchemaSection {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FieldType {
    #[default]
    Boolean,
    String,
    Number,
    Enum,
    Account,
    Model,
    ImageModel,
    AgentProfile,
    PermissionRuleSet,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Field {
    #[serde(rename = "type")]
    pub kind: FieldType,
    pub label: String,
    pub description: Option<String>,
    pub section: Option<String>,
    pub scopes: Option<Vec<String>>,
    /// Present when `visibleWhen` can hide the field.
    pub visible_when: Option<Value>,
    pub advanced: bool,
    pub default: Option<Value>,
    pub format: Option<String>,
    pub placeholder: Option<String>,
    pub max_length: Option<usize>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub unit: Option<String>,
    pub options: Vec<EnumOption>,
    /// Account fields: one kind or several.
    #[serde(rename = "kind")]
    pub account_kind: Value,
    pub platform: Option<String>,
    pub capability: Option<String>,
    pub reasoning: bool,
}

impl Field {
    /// The account kinds an account field accepts, in declared order.
    pub fn account_kinds(&self) -> Vec<&str> {
        match &self.account_kind {
            Value::String(kind) => vec![kind],
            Value::Array(kinds) => kinds.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        }
    }

    /// The levels the field can be set at.
    pub fn allows(&self, scope: &str) -> bool {
        match &self.scopes {
            Some(scopes) => scopes.iter().any(|s| s == scope),
            None => true,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct EnumOption {
    pub value: String,
    pub label: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Source {
    pub locked: bool,
    pub profile: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Enabled {
    pub value: bool,
    pub source: Source,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Resolved {
    pub value: Value,
    pub source: Source,
    pub visible: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Stored {
    pub enabled: Option<bool>,
    pub settings: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Availability {
    pub configured: bool,
    pub available: bool,
    pub reason: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogEntry {
    pub id: String,
    pub name: Option<String>,
    pub source: String,
    pub version: Option<String>,
    pub sdk_version: Option<String>,
    pub path: Option<String>,
    pub state: String,
    pub trust_state: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub adds: Vec<ConsentItem>,
    pub consent: Option<Consent>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ConsentItem {
    pub kind: String,
    pub text: String,
    pub broad: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Consent {
    pub update: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct PlatformUse {
    pub platform: String,
    pub scopes: Vec<String>,
    pub origins: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SecretField {
    pub label: String,
    pub help: Option<String>,
    pub multiline: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct AccountKind {
    pub kind: String,
    pub label: String,
    pub platform: Option<String>,
    pub fields: Map<String, Value>,
    pub secret: Option<SecretField>,
    pub secrets: Option<Map<String, Value>>,
    /// `"extension"` or an `oauth2` provider: the kind signs in.
    pub provider: Value,
    pub origins: Vec<String>,
    pub test: bool,
}

impl AccountKind {
    pub fn signs_in(&self) -> bool {
        !self.provider.is_null()
    }

    /// The kind's own fields; `name` is the account name, never a field.
    pub fn own_fields(&self) -> Vec<(String, Field)> {
        let mut fields = entries::<Field>(&self.fields);
        fields.retain(|(key, _)| key != "name");
        fields
    }

    /// The typed-in secrets by name; the `secret` shorthand is `secret`.
    pub fn secret_fields(&self) -> Vec<(String, SecretField)> {
        match &self.secrets {
            Some(secrets) => entries(secrets),
            None => self
                .secret
                .iter()
                .map(|field| ("secret".to_string(), field.clone()))
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    pub kind: String,
    pub id: String,
    pub name: String,
    pub fields: Map<String, Value>,
    /// `user` or `project`.
    pub level: String,
    pub project_id: Option<String>,
    /// `ready`, `needs_sign_in`, `failed` or `unavailable`.
    pub state: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Accounts {
    pub accounts: Vec<Account>,
    pub kinds: Vec<AccountKind>,
}
