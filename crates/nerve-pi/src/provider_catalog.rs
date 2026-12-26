//! The custom providers and models of `config/providers.json`. Port of
//! `domains/providers/provider-catalog.store.ts`. Request parameters and the stored file are
//! validated by their schemas outside this crate; these are the edits.

use crate::ports::PortFuture;
use serde_json::{Map, Value, json};

/// Applied to the stored `providers.json` to get the next one.
pub type Change = Box<dyn FnOnce(&Value) -> Value + Send>;

/// The `providers` section of the home configuration.
pub trait ProviderConfig: Send + Sync {
    fn current(&self) -> PortFuture<'_, Value>;
    /// One settings mutation at a time: validates and writes what `change` returns, and
    /// returns what is now stored.
    fn update(&self, change: Change) -> PortFuture<'_, Result<Value, String>>;
}

fn entries<'a>(config: &'a Value, name: &str) -> impl Iterator<Item = &'a Value> {
    config[name].as_array().into_iter().flatten()
}

fn literal(headers: &Value) -> Map<String, Value> {
    let headers = headers.as_object().into_iter().flatten();
    headers
        .filter_map(|(name, source)| Some((name.clone(), source.get("value")?.clone())))
        .collect()
}

fn with_literal_headers(entry: &Value) -> Value {
    let mut entry = entry.clone();
    if let Some(headers) = entry.get("headers").map(literal) {
        entry["headers"] = headers.into();
    }
    entry
}

/// What clients see (`ProviderCatalog`): no credential references and no authentication.
pub fn catalog_of(config: &Value) -> Value {
    let providers: Vec<Value> = entries(config, "providers")
        .map(|provider| {
            let mut provider = provider.clone();
            provider["headers"] = literal(&provider["headers"]).into();
            provider
        })
        .collect();
    let models: Vec<Value> = entries(config, "models")
        .map(with_literal_headers)
        .collect();
    json!({ "version": 1, "providers": providers, "models": models })
}

/// The id and display name of every custom provider.
pub fn display_names(config: &Value) -> impl Iterator<Item = (String, String)> + '_ {
    entries(config, "providers").filter_map(|provider| {
        let name = provider["displayName"].as_str()?;
        Some((provider["id"].as_str()?.to_owned(), name.to_owned()))
    })
}

/// The headers to write: the stored `{ credential }` references, which catalog reads hide,
/// and the literal ones of the catalog. A literal header of the same name replaces one.
fn stored_headers(literal: &Value, previous: Option<&Value>) -> Map<String, Value> {
    let empty = Map::new();
    let literal = literal.as_object().unwrap_or(&empty);
    let names: Vec<String> = literal.keys().map(|name| name.to_lowercase()).collect();
    let previous = previous.and_then(Value::as_object).unwrap_or(&empty);
    let mut headers: Map<String, Value> = previous
        .iter()
        .filter(|(name, source)| {
            source.get("credential").is_some() && !names.contains(&name.to_lowercase())
        })
        .map(|(name, source)| (name.clone(), source.clone()))
        .collect();
    for (name, value) in literal {
        headers.insert(name.clone(), json!({ "value": value }));
    }
    headers
}

/// The stored form of an edited catalog, keeping what `stored` has and the catalog hides.
fn write(stored: &Value, catalog: &Value) -> Value {
    let providers: Vec<Value> = entries(catalog, "providers")
        .map(|provider| {
            let previous = entries(stored, "providers").find(|item| item["id"] == provider["id"]);
            let headers =
                stored_headers(&provider["headers"], previous.map(|item| &item["headers"]));
            let mut provider = provider.clone();
            provider["headers"] = headers.into();
            provider
        })
        .collect();
    let models: Vec<Value> = entries(catalog, "models")
        .map(|model| {
            let previous = entries(stored, "models").find(|item| {
                item["provider"] == model["provider"] && item["modelId"] == model["modelId"]
            });
            let headers = stored_headers(&model["headers"], previous.map(|item| &item["headers"]));
            let mut model = model.clone();
            if model.get("headers").is_some() || !headers.is_empty() {
                model["headers"] = headers.into();
            }
            model
        })
        .collect();
    let mut next = json!({ "version": 1, "providers": providers, "models": models });
    if let Some(authentication) = stored.get("authentication") {
        next["authentication"] = authentication.clone();
    }
    next
}

#[derive(Debug, Clone)]
pub enum Edit {
    UpsertProvider(Value),
    DeleteProvider(String),
    UpsertModel(Value),
    DeleteModel { provider: String, model_id: String },
}

/// `providers.json` after `edit`.
pub fn apply(stored: &Value, edit: Edit) -> Value {
    let mut catalog = catalog_of(stored);
    let list = |catalog: &mut Value, name: &str, keep: &dyn Fn(&Value) -> bool| {
        if let Some(list) = catalog[name].as_array_mut() {
            list.retain(|item| keep(item));
        }
    };
    let push = |catalog: &mut Value, name: &str, item: Value| {
        if let Some(list) = catalog[name].as_array_mut() {
            list.push(item);
        }
    };
    match edit {
        Edit::UpsertProvider(provider) => {
            let id = provider["id"].clone();
            list(&mut catalog, "providers", &|item| item["id"] != id);
            push(&mut catalog, "providers", provider);
        }
        Edit::DeleteProvider(id) => {
            list(&mut catalog, "providers", &|item| item["id"] != id.as_str());
            list(&mut catalog, "models", &|item| {
                item["provider"] != id.as_str()
            });
        }
        Edit::UpsertModel(model) => {
            let (provider, id) = (model["provider"].clone(), model["modelId"].clone());
            list(&mut catalog, "models", &|item| {
                item["provider"] != provider || item["modelId"] != id
            });
            push(&mut catalog, "models", model);
        }
        Edit::DeleteModel { provider, model_id } => {
            list(&mut catalog, "models", &|item| {
                item["provider"] != provider.as_str() || item["modelId"] != model_id.as_str()
            });
        }
    }
    write(stored, &catalog)
}

#[cfg(test)]
#[path = "tests/provider_catalog.rs"]
mod tests;
