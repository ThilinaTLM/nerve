//! An extension as the host knows it: the plain data of its definition and the script that
//! holds its code. Built-in ones are compiled in (`js/build.mjs`); installed ones are read
//! from their folders.

use nerve_compat::json::WholeNumber as _;
use crate::quick::MethodSpec;
use nerve_config::extensions::{Definition, Migration};
use nerve_contracts::{AccountKind, PlatformUse, SettingsSchema};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Permissions {
    #[serde(default)]
    pub network: Vec<String>,
    /// `image`, `vision`, `text`.
    #[serde(default)]
    pub models: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Requires {
    pub account: Option<String>,
}

fn one_or_many<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(input)? {
        Value::String(one) => vec![one],
        Value::Array(many) => many
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    })
}

/// A `quick_script` namespace. Hooks are present as `true`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NamespaceData {
    pub id: String,
    pub label: Option<String>,
    /// Boolean settings of which one must be on.
    #[serde(deserialize_with = "one_or_many")]
    pub enabled_by: Vec<String>,
    pub requires: Requires,
    pub availability: bool,
    pub configuration: bool,
    /// A namespace only other namespaces' scripts use.
    #[serde(default)]
    pub helper: bool,
    pub summary: String,
    pub rules: Vec<String>,
    pub types: String,
    pub docs: Vec<DocData>,
    /// By dotted path, in declaration order.
    pub methods: Map<String, Value>,
}

impl NamespaceData {
    pub fn specs(&self) -> Vec<MethodSpec> {
        self.methods
            .iter()
            .map(|(path, data)| {
                let mut spec = MethodSpec::deserialize(data).unwrap_or_default();
                spec.path.clone_from(path);
                spec
            })
            .collect()
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DocData {
    pub id: String,
    pub when_to_read: String,
    pub file: String,
}

/// A direct tool.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ToolData {
    pub name: String,
    pub label: Option<String>,
    pub description: String,
    pub parameters: Value,
    pub risk: Option<crate::script::MethodRisk>,
    /// `<namespace>.<path>` when the tool is a method under another name.
    pub method: Option<String>,
    #[serde(rename = "enabledBy", deserialize_with = "one_or_many")]
    pub enabled_by: Vec<String>,
    pub requires: Requires,
    pub availability: bool,
    pub present: bool,
    pub view: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Data {
    id: String,
    name: String,
    description: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    enabled_by_default: bool,
    settings: Map<String, Value>,
    #[serde(default)]
    accounts: Map<String, Value>,
    #[serde(default)]
    uses: Vec<PlatformUse>,
    #[serde(default)]
    permissions: Permissions,
    #[serde(default)]
    limits: BTreeMap<String, u64>,
    #[serde(default)]
    namespaces: Vec<NamespaceData>,
    #[serde(default)]
    tools: Vec<ToolData>,
    prelude: Option<String>,
}

#[derive(Clone)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub description: String,
    /// A lucide name or an SVG path, as declared.
    pub icon: String,
    /// `builtin`, `user` or `project`.
    pub source: &'static str,
    pub enabled_by_default: bool,
    pub settings_version: u64,
    pub settings: SettingsSchema,
    pub migrations: BTreeMap<u64, Migration>,
    pub accounts: Vec<AccountKind>,
    pub uses: Vec<PlatformUse>,
    pub permissions: Permissions,
    pub limits: BTreeMap<String, u64>,
    pub namespaces: Vec<NamespaceData>,
    pub tools: Vec<ToolData>,
    /// Trusted helper globals of its namespaces.
    pub prelude: Option<String>,
    /// The classic script that registers the definition.
    pub bundle: Arc<str>,
    /// Markdown by declared `file`.
    pub docs: BTreeMap<String, String>,
}

impl std::fmt::Debug for Extension {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Extension")
            .field("id", &self.id)
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

impl Extension {
    /// Reads the plain data of a definition (`manifest.json`, or what `describe` answers).
    /// Replaces a declared `*.svg` path with the file as a data URL.
    pub(crate) fn set_icon_file(&mut self, svg: &str) {
        if self.icon.ends_with(".svg") {
            let encoded = nerve_compat::url::encode_uri_component(svg);
            self.icon = format!("data:image/svg+xml,{encoded}");
        }
    }

    pub fn from_data(
        data: &str,
        source: &'static str,
        bundle: Arc<str>,
        docs: BTreeMap<String, String>,
    ) -> Result<Self, String> {
        let data: Data = serde_json::from_str(data).map_err(|e| e.to_string())?;
        let mut settings = data.settings;
        let settings_version = settings.remove("version").and_then(|v| v.whole_u64());
        settings.remove("migrations");
        let settings = serde_json::from_value(Value::Object(settings))
            .map_err(|e| format!("settings: {e}"))?;
        let accounts = data
            .accounts
            .into_iter()
            .map(|(kind, mut value)| {
                if let Some(object) = value.as_object_mut() {
                    object.insert("kind".into(), kind.clone().into());
                }
                serde_json::from_value(value).map_err(|e| format!("accounts.{kind}: {e}"))
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            id: data.id,
            name: data.name,
            description: data.description,
            icon: data.icon,
            source,
            enabled_by_default: data.enabled_by_default,
            settings_version: settings_version.unwrap_or(1),
            settings,
            migrations: BTreeMap::new(),
            accounts,
            uses: data.uses,
            permissions: data.permissions,
            limits: data.limits,
            namespaces: data.namespaces,
            tools: data.tools,
            prelude: data.prelude,
            bundle,
            docs,
        })
    }

    pub fn builtin(&self) -> bool {
        self.source == "builtin"
    }

    /// What `nerve-config` resolves settings against.
    pub fn definition(&self) -> Definition {
        Definition {
            id: self.id.clone(),
            settings_version: self.settings_version,
            enabled_by_default: self.enabled_by_default,
            settings: self.settings.clone(),
            migrations: self.migrations.clone(),
        }
    }

    pub fn namespace(&self, id: &str) -> Option<&NamespaceData> {
        self.namespaces.iter().find(|n| n.id == id)
    }

    pub fn tool(&self, name: &str) -> Option<&ToolData> {
        self.tools.iter().find(|t| t.name == name)
    }
}
