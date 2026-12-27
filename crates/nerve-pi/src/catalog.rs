//! The cached provider and model catalog of the sidecar, custom models, thinking levels and
//! the model list. Everything here runs in memory: it is read inside database jobs.
//!
//! Port of `harness/src/models/resolution.ts`, the `resolvedModels` methods of
//! `providers/provider-catalog.store.ts` and pi-ai's thinking level helpers.
//!
//! Models and `providers.json` entries stay ordered JSON: pi reads members Rust does not
//! know, and the order of `headers` and `compat` reaches the provider request. Entries must
//! have the contract defaults applied (`nerve-config` parses the file).

use crate::ports::{HeaderSecrets, SecretError};
use nerve_compat::json::WholeNumber as _;
use serde_json::{Map, Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

pub const THINKING_LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

const FAUX_PROVIDER: &str = "nerve-faux";

/// pi's `getSupportedThinkingLevels`.
pub fn supported_thinking_levels(model: &Value) -> Vec<&'static str> {
    if model["reasoning"] != true {
        return vec!["off"];
    }
    THINKING_LEVELS
        .into_iter()
        .filter(|level| match model["thinkingLevelMap"].get(*level) {
            Some(Value::Null) => false,
            mapped => mapped.is_some() || !matches!(*level, "xhigh" | "max"),
        })
        .collect()
}

/// pi's `clampThinkingLevel`: the requested level, else the next higher supported one, else
/// the next lower one.
pub fn clamp_thinking_level(model: &Value, requested: &str) -> &'static str {
    let available = supported_thinking_levels(model);
    let fallback = available.first().copied().unwrap_or("off");
    let Some(index) = THINKING_LEVELS.iter().position(|level| *level == requested) else {
        return fallback;
    };
    THINKING_LEVELS[index..]
        .iter()
        .chain(THINKING_LEVELS[..index].iter().rev())
        .find(|level| available.contains(level))
        .copied()
        .unwrap_or(fallback)
}

/// A built-in provider and how it can be signed in to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinProvider {
    pub id: String,
    pub name: String,
    pub supports_api_key: bool,
    /// What the OAuth sign-in is called, if the provider has one.
    pub oauth_name: Option<String>,
}

impl BuiltinProvider {
    fn parse(value: &Value) -> Option<BuiltinProvider> {
        let id = value["id"].as_str()?;
        let oauth = &value["oauth"];
        Some(BuiltinProvider {
            id: id.to_owned(),
            name: value["name"].as_str().unwrap_or(id).to_owned(),
            supports_api_key: value["supportsApiKey"] == true,
            oauth_name: oauth["loginLabel"]
                .as_str()
                .or_else(|| oauth["name"].as_str())
                .map(str::to_owned),
        })
    }
}

/// The catalog of one `catalog.get` answer.
#[derive(Debug, Default)]
pub struct Snapshot {
    /// Built-in providers, in pi's order.
    providers: Vec<BuiltinProvider>,
    /// Faux, dev bench, then built-in models, without the listing-only members.
    models: Vec<Value>,
    /// Indexes into `models` of the dev bench models.
    dev_bench: Vec<usize>,
}

impl Snapshot {
    pub fn parse(result: &Value) -> Snapshot {
        let providers = result["providers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(BuiltinProvider::parse)
            .collect();
        let mut snapshot = Snapshot {
            providers,
            ..Snapshot::default()
        };
        for model in result["models"].as_array().into_iter().flatten() {
            let mut model = model.clone();
            if let Some(object) = model.as_object_mut() {
                object.shift_remove("supportedThinkingLevels");
                if object.shift_remove("faux") == Some(Value::Bool(true)) {
                    snapshot.dev_bench.push(snapshot.models.len());
                }
            }
            snapshot.models.push(model);
        }
        snapshot
    }

    pub fn is_builtin_provider(&self, provider: &str) -> bool {
        self.providers.iter().any(|known| known.id == provider)
    }

    pub fn providers(&self) -> &[BuiltinProvider] {
        &self.providers
    }

    fn find(&self, provider: &str, model_id: &str) -> Option<&Value> {
        self.models
            .iter()
            .find(|model| model["provider"] == provider && model["id"] == model_id)
    }

    fn of_provider<'a>(&'a self, provider: &'a str) -> impl Iterator<Item = &'a Value> {
        self.models
            .iter()
            .filter(move |model| model["provider"] == provider)
    }

    fn faux(&self) -> Option<&Value> {
        self.of_provider(FAUX_PROVIDER).next()
    }

    /// The pi model of a custom or manual entry. Missing `api` and `baseUrl` come from the
    /// built-in model of the same id, else the provider's first one; without both the entry
    /// is not a custom model.
    pub fn custom_model(&self, entry: &Value) -> Option<Value> {
        let provider = entry["provider"].as_str()?;
        let model_id = entry["modelId"].as_str()?;
        let template = if truthy(&entry["api"]) && truthy(&entry["baseUrl"]) {
            None
        } else if self.is_builtin_provider(provider) {
            self.find(provider, model_id)
                .or_else(|| self.of_provider(provider).next())
        } else {
            None
        };
        let own_or_template = |name: &str| {
            present(entry, name).or_else(|| template.and_then(|model| present(model, name)))
        };
        let api = own_or_template("api").filter(|value| truthy(value))?;
        let base_url = own_or_template("baseUrl").filter(|value| truthy(value))?;

        let mut levels = own_or_template("thinkingLevelMap")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if let Some(supported) = entry["supportedThinkingLevels"].as_array() {
            for level in THINKING_LEVELS {
                if !supported.iter().any(|value| value == level) {
                    levels.insert(level.to_owned(), Value::Null);
                } else if match levels.get(level) {
                    Some(mapped) => mapped.is_null(),
                    None => matches!(level, "xhigh" | "max"),
                } {
                    levels.insert(level.to_owned(), level.into());
                }
            }
        }

        let mut model = Map::new();
        model.insert("id".into(), model_id.into());
        if let Some(name) = entry.get("name") {
            model.insert("name".into(), name.clone());
        }
        model.insert("api".into(), api.clone());
        model.insert("provider".into(), provider.into());
        model.insert("baseUrl".into(), base_url.clone());
        if let Some(reasoning) = entry.get("reasoning") {
            model.insert("reasoning".into(), reasoning.clone());
        }
        model.insert("thinkingLevelMap".into(), levels.into());
        let zero_cost = || json!({ "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0 });
        for (name, fallback) in [
            ("input", json!(["text"])),
            ("cost", zero_cost()),
            ("contextWindow", json!(0)),
            ("maxTokens", json!(0)),
        ] {
            let value = own_or_template(name).cloned().unwrap_or(fallback);
            model.insert(name.into(), value);
        }
        if let Some(value) = own_or_template("samplingParams") {
            model.insert("samplingParams".into(), value.clone());
        }
        let mut headers = Map::new();
        for source in [template, Some(entry)].into_iter().flatten() {
            extend(&mut headers, &source["headers"]);
        }
        model.insert("headers".into(), headers.into());
        if let Some(value) = own_or_template("compat") {
            model.insert("compat".into(), value.clone());
        }
        Some(model.into())
    }

    /// The model of a selection: custom entry, dev bench or built-in, else the faux model.
    /// A caller that needs this exact model compares `provider` and `id`.
    pub fn resolve(&self, provider: &str, model_id: &str, custom: &[Value]) -> Option<Value> {
        let entry = custom
            .iter()
            .find(|entry| entry["provider"] == provider && entry["modelId"] == model_id);
        if let Some(model) = entry.and_then(|entry| self.custom_model(entry)) {
            return Some(model);
        }
        let dev_bench = self
            .dev_bench
            .iter()
            .filter_map(|index| self.models.get(*index))
            .find(|model| model["provider"] == provider && model["id"] == model_id);
        let builtin = || {
            self.is_builtin_provider(provider)
                .then(|| self.find(provider, model_id))
                .flatten()
        };
        dev_bench.or_else(builtin).or_else(|| self.faux()).cloned()
    }

    /// Picker order: faux, dev bench, built-in, custom. A duplicate keeps the first
    /// position and the last value.
    pub fn list(&self, custom: &[Value]) -> Vec<ListedModel> {
        let mut listed: Vec<ListedModel> = Vec::new();
        let mut positions = std::collections::HashMap::new();
        let builtin = self
            .models
            .iter()
            .enumerate()
            .map(|(index, model)| ListedModel::new(model, self.dev_bench.contains(&index)));
        let custom = custom
            .iter()
            .filter_map(|entry| self.custom_model(entry))
            .map(|model| ListedModel::new(&model, false));
        for model in builtin.chain(custom) {
            let key = (model.provider.clone(), model.model_id.clone());
            match positions.get(&key) {
                Some(&index) => listed[index] = model,
                None => {
                    positions.insert(key, listed.len());
                    listed.push(model);
                }
            }
        }
        listed
    }
}

/// One entry of the model list.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedModel {
    pub provider: String,
    pub model_id: String,
    pub name: String,
    pub reasoning: bool,
    pub supported_thinking_levels: Vec<&'static str>,
    pub input: Vec<String>,
    pub context_window: u64,
    pub max_output_tokens: u64,
    /// A dev bench model: selectable without credentials.
    pub faux: bool,
}

impl ListedModel {
    pub fn new(model: &Value, faux: bool) -> ListedModel {
        let text = |name: &str| model[name].as_str().unwrap_or_default().to_owned();
        let model_id = text("id");
        let name = text("name");
        ListedModel {
            provider: text("provider"),
            name: if name.is_empty() {
                model_id.clone()
            } else {
                name
            },
            model_id,
            reasoning: model["reasoning"] == true,
            supported_thinking_levels: supported_thinking_levels(model),
            input: match model["input"].as_array() {
                Some(input) => input
                    .iter()
                    .filter_map(|value| value.as_str().map(str::to_owned))
                    .collect(),
                None => vec!["text".to_owned()],
            },
            context_window: model["contextWindow"].whole_u64().unwrap_or(0),
            max_output_tokens: model["maxTokens"].whole_u64().unwrap_or(0),
            faux,
        }
    }
}

/// `??`: a member that is neither missing nor null.
fn present<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    value.get(name).filter(|member| !member.is_null())
}

fn truthy(value: &Value) -> bool {
    value.as_str().is_some_and(|text| !text.is_empty())
}

fn extend(target: &mut Map<String, Value>, source: &Value) {
    for (name, value) in source.as_object().into_iter().flatten() {
        target.insert(name.clone(), value.clone());
    }
}

/// `headers` of an entry with `{value}` sources replaced by their value and `{credential}`
/// references looked up. A missing credential is skipped here and fails a `strict` caller.
async fn resolve_headers(
    headers: &Value,
    secrets: Option<&dyn HeaderSecrets>,
    strict: bool,
    into: &mut Map<String, Value>,
) -> Result<(), SecretError> {
    for (name, source) in headers.as_object().into_iter().flatten() {
        let value = match (
            present(source, "value"),
            source["credential"].as_str(),
            secrets,
        ) {
            (Some(value), ..) => Some(value.clone()),
            (None, Some(credential), Some(secrets)) => {
                secrets.get(credential).await?.map(Value::from)
            }
            _ => None,
        };
        match value {
            Some(value) => {
                into.insert(name.clone(), value);
            }
            None if strict => {
                return Err(SecretError("Model header credential unavailable".into()));
            }
            None => {}
        }
    }
    Ok(())
}

/// A `models` entry of `providers.json` completed with its provider's `api`, `baseUrl`,
/// `compat` and headers. Without `secrets`, only literal headers are kept (the list, clamp
/// and info paths). `strict` is the captured-configuration path of a model turn.
pub async fn custom_entry(
    config: &Value,
    entry: &Value,
    secrets: Option<&dyn HeaderSecrets>,
    strict: bool,
) -> Result<Value, SecretError> {
    let provider = provider_of(config, entry);
    let mut headers = Map::new();
    if let Some(provider) = provider {
        resolve_headers(&provider["headers"], secrets, strict, &mut headers).await?;
    }
    resolve_headers(&entry["headers"], secrets, strict, &mut headers).await?;
    Ok(merge_entry(provider, entry, headers))
}

/// [`custom_entry`] for every model, with literal headers only.
pub fn literal_entries(config: &Value) -> Vec<Value> {
    config["models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let provider = provider_of(config, entry);
            let mut headers = Map::new();
            for owner in [provider, Some(entry)].into_iter().flatten() {
                for (name, source) in owner["headers"].as_object().into_iter().flatten() {
                    if let Some(value) = present(source, "value") {
                        headers.insert(name.clone(), value.clone());
                    }
                }
            }
            merge_entry(provider, entry, headers)
        })
        .collect()
}

fn provider_of<'a>(config: &'a Value, entry: &Value) -> Option<&'a Value> {
    // A `Map` of the providers by id: the last duplicate wins.
    config["providers"]
        .as_array()?
        .iter()
        .rfind(|provider| provider["id"] == entry["provider"])
}

fn merge_entry(provider: Option<&Value>, entry: &Value, headers: Map<String, Value>) -> Value {
    let mut merged = entry.clone();
    let Some(object) = merged.as_object_mut() else {
        return merged;
    };
    for name in ["api", "baseUrl", "compat"] {
        let inherited = provider.and_then(|provider| present(provider, name));
        if present(entry, name).is_none()
            && let Some(value) = inherited
        {
            object.insert(name.to_owned(), value.clone());
        }
    }
    object.insert("headers".to_owned(), headers.into());
    merged
}

/// The published snapshot and its generation.
#[derive(Default)]
pub struct Catalog {
    snapshot: RwLock<Arc<Snapshot>>,
    generation: AtomicU64,
}

impl Catalog {
    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.snapshot.read().unwrap().clone()
    }

    /// Changes whenever the catalog or a credential does, so callers can tell whether what
    /// they captured is current.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    pub fn publish(&self, snapshot: Snapshot) {
        let mut current = self.snapshot.write().unwrap();
        *current = Arc::new(snapshot);
        self.bump();
    }

    /// For a credential set, delete or sign-in; not for a token refresh.
    pub fn bump(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
#[path = "tests/catalog.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/catalog_differential.rs"]
mod differential;
