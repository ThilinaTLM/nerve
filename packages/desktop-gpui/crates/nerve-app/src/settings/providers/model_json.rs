//! The JSON of one custom model (the web's `model-definition-json`): the
//! contracts' `piModelConfigSchema` as checks with its messages, and the
//! `ModelDefinition` it becomes.

use serde_json::{Map, Value, json};

pub const DEFAULT_MODEL_JSON: &str = r#"{
  "id": "model-id",
  "name": "Model name",
  "reasoning": false,
  "input": [
    "text"
  ],
  "contextWindow": 128000,
  "maxTokens": 16384,
  "cost": {
    "input": 0,
    "output": 0,
    "cacheRead": 0,
    "cacheWrite": 0
  }
}"#;

pub const APIS: [&str; 10] = [
    "openai-completions",
    "openai-responses",
    "azure-openai-responses",
    "openai-codex-responses",
    "anthropic-messages",
    "bedrock-converse-stream",
    "google-generative-ai",
    "google-vertex",
    "mistral-conversations",
    "pi-messages",
];

const LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];
const RATES: [&str; 4] = ["input", "output", "cacheRead", "cacheWrite"];
const KEYS: [&str; 12] = [
    "id",
    "name",
    "api",
    "reasoning",
    "thinkingLevelMap",
    "input",
    "cost",
    "contextWindow",
    "maxTokens",
    "samplingParams",
    "headers",
    "compat",
];

/// What the JSON shows of a stored definition, in the order it is written.
const SHOWN: [(&str, &str); 12] = [
    ("id", "modelId"),
    ("name", "name"),
    ("api", "api"),
    ("reasoning", "reasoning"),
    ("input", "input"),
    ("thinkingLevelMap", "thinkingLevelMap"),
    ("contextWindow", "contextWindow"),
    ("maxTokens", "maxTokens"),
    ("cost", "cost"),
    ("samplingParams", "samplingParams"),
    ("headers", "headers"),
    ("compat", "compat"),
];

fn kind(value: Option<&Value>) -> &'static str {
    match value {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

fn wrong(path: &str, expected: &str, value: Option<&Value>) -> String {
    let message = format!(
        "Invalid input: expected {expected}, received {}",
        kind(value)
    );
    at(path, &message)
}

fn at(path: &str, message: &str) -> String {
    if path.is_empty() {
        message.to_string()
    } else {
        format!("{path}: {message}")
    }
}

fn options(path: &str, allowed: &[&str]) -> String {
    let list: Vec<String> = allowed.iter().map(|v| format!("\"{v}\"")).collect();
    at(
        path,
        &format!("Invalid option: expected one of {}", list.join("|")),
    )
}

fn filled(path: &str, value: &Value) -> Result<(), String> {
    match value.as_str() {
        Some("") => Err(at(
            path,
            "Too small: expected string to have >=1 characters",
        )),
        Some(_) => Ok(()),
        None => Err(wrong(path, "string", Some(value))),
    }
}

fn number(path: &str, value: Option<&Value>, whole: bool) -> Result<(), String> {
    let Some(n) = value.and_then(Value::as_f64) else {
        return Err(wrong(path, "number", value));
    };
    if whole && n.fract() != 0.0 {
        return Err(at(path, "Invalid input: expected int, received number"));
    }
    if n < 0.0 {
        return Err(at(path, "Too small: expected number to be >=0"));
    }
    Ok(())
}

fn record<'a>(path: &str, value: &'a Value) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| wrong(path, "record", Some(value)))
}

/// Rates default to 0; keys the schema does not name are dropped, as it does.
fn cost(value: &Value) -> Result<Value, String> {
    fn rates(path: &str, value: &Map<String, Value>) -> Result<Map<String, Value>, String> {
        let mut out = Map::new();
        for key in RATES {
            let rate = match value.get(key) {
                Some(rate) => {
                    number(&format!("{path}.{key}"), Some(rate), false)?;
                    rate.clone()
                }
                None => json!(0),
            };
            out.insert(key.into(), rate);
        }
        Ok(out)
    }
    let map = value
        .as_object()
        .ok_or_else(|| wrong("cost", "object", Some(value)))?;
    let mut out = rates("cost", map)?;
    if let Some(tiers) = map.get("tiers") {
        let list = tiers
            .as_array()
            .ok_or_else(|| wrong("cost.tiers", "array", Some(tiers)))?;
        let mut checked = Vec::new();
        for (index, tier) in list.iter().enumerate() {
            let path = format!("cost.tiers.{index}");
            let map = tier
                .as_object()
                .ok_or_else(|| wrong(&path, "object", Some(tier)))?;
            let mut tier = rates(&path, map)?;
            let above = map.get("inputTokensAbove");
            number(&format!("{path}.inputTokensAbove"), above, true)?;
            tier.insert(
                "inputTokensAbove".into(),
                above.cloned().unwrap_or_default(),
            );
            checked.push(Value::Object(tier));
        }
        out.insert("tiers".into(), Value::Array(checked));
    }
    Ok(Value::Object(out))
}

/// The model object with the schema's defaults filled in, or its first
/// problem.
fn check(value: &Value) -> Result<Map<String, Value>, String> {
    let map = value
        .as_object()
        .ok_or_else(|| wrong("", "object", Some(value)))?;
    let id = map.get("id");
    filled("id", id.ok_or_else(|| wrong("id", "string", None))?)?;
    if let Some(name) = map.get("name") {
        filled("name", name)?;
    }
    if let Some(api) = map.get("api")
        && !api.as_str().is_some_and(|a| APIS.contains(&a))
    {
        return Err(options("api", &APIS));
    }
    let reasoning = map.get("reasoning").cloned().unwrap_or(json!(false));
    if !reasoning.is_boolean() {
        return Err(wrong("reasoning", "boolean", Some(&reasoning)));
    }
    if let Some(levels) = map.get("thinkingLevelMap") {
        let levels = record("thinkingLevelMap", levels)?;
        for (level, mapped) in levels {
            if LEVELS.contains(&level.as_str()) && !mapped.is_string() && !mapped.is_null() {
                let path = format!("thinkingLevelMap.{level}");
                return Err(wrong(&path, "string", Some(mapped)));
            }
        }
        if let Some(unknown) = levels.keys().find(|k| !LEVELS.contains(&k.as_str())) {
            let message = format!("Unrecognized key: \"{unknown}\"");
            return Err(at("thinkingLevelMap", &message));
        }
    }
    let input = map.get("input").cloned().unwrap_or(json!(["text"]));
    let kinds = input
        .as_array()
        .ok_or_else(|| wrong("input", "array", Some(&input)))?;
    if kinds.is_empty() {
        return Err(at("input", "Too small: expected array to have >=1 items"));
    }
    if let Some(index) = kinds
        .iter()
        .position(|k| !matches!(k.as_str(), Some("text" | "image")))
    {
        return Err(options(&format!("input.{index}"), &["text", "image"]));
    }
    let cost = match map.get("cost") {
        Some(value) => cost(value)?,
        None => cost(&json!({}))?,
    };
    let context = map.get("contextWindow").cloned().unwrap_or(json!(128_000));
    number("contextWindow", Some(&context), true)?;
    let max = map.get("maxTokens").cloned().unwrap_or(json!(16_384));
    number("maxTokens", Some(&max), true)?;
    if let Some(params) = map.get("samplingParams") {
        record("samplingParams", params)?;
    }
    if let Some(headers) = map.get("headers") {
        for (name, value) in record("headers", headers)? {
            if !value.is_string() {
                return Err(wrong(&format!("headers.{name}"), "string", Some(value)));
            }
        }
    }
    if let Some(compat) = map.get("compat") {
        record("compat", compat)?;
    }
    let unknown: Vec<String> = map
        .keys()
        .filter(|k| !KEYS.contains(&k.as_str()))
        .map(|k| format!("\"{k}\""))
        .collect();
    if !unknown.is_empty() {
        let plural = if unknown.len() == 1 { "key" } else { "keys" };
        return Err(format!("Unrecognized {plural}: {}", unknown.join(", ")));
    }
    let mut out = map.clone();
    out.insert("reasoning".into(), reasoning);
    out.insert("input".into(), input);
    out.insert("cost".into(), cost);
    out.insert("contextWindow".into(), context);
    out.insert("maxTokens".into(), max);
    Ok(out)
}

/// The levels pi offers for a model.
fn supported_levels(model: &Map<String, Value>) -> Vec<&'static str> {
    if model.get("reasoning") != Some(&Value::Bool(true)) {
        return vec!["off"];
    }
    let map = model.get("thinkingLevelMap").and_then(Value::as_object);
    LEVELS
        .into_iter()
        .filter(|level| match map.and_then(|m| m.get(*level)) {
            Some(Value::Null) => false,
            Some(_) => true,
            None => !matches!(*level, "xhigh" | "max"),
        })
        .collect()
}

/// Reads the dialog's text as the definition to store. `stored` is the model
/// being edited: its id stays, and so does what the JSON never shows (a
/// `baseUrl` of older data).
pub fn parse_model_json(
    text: &str,
    provider: &str,
    stored: Option<&Value>,
) -> Result<Value, String> {
    if provider.is_empty() {
        return Err("Select a provider.".into());
    }
    let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if value
        .as_object()
        .is_some_and(|m| m.contains_key("providers"))
    {
        return Err(
            "Paste one model object from the provider's models array, not the full \
                    providers configuration."
                .into(),
        );
    }
    let config = check(&value)?;
    let id = config["id"].clone();
    if let Some(existing) = stored.and_then(|s| s["modelId"].as_str())
        && id != existing
    {
        return Err(format!(
            "Model id cannot be changed while editing ({existing})."
        ));
    }
    let mut model = Map::new();
    model.insert("provider".into(), json!(provider));
    model.insert("modelId".into(), id.clone());
    model.insert("name".into(), config.get("name").cloned().unwrap_or(id));
    let levels = supported_levels(&config);
    for key in [
        "api",
        "reasoning",
        "thinkingLevelMap",
        "input",
        "cost",
        "contextWindow",
        "maxTokens",
        "samplingParams",
        "headers",
        "compat",
    ] {
        if let Some(value) = config.get(key) {
            model.insert(key.into(), value.clone());
        }
        if key == "reasoning" {
            model.insert("supportedThinkingLevels".into(), json!(levels));
        }
    }
    if let Some(stored) = stored.and_then(Value::as_object) {
        for (key, value) in stored {
            let shown = key == "provider"
                || key == "supportedThinkingLevels"
                || SHOWN.iter().any(|(_, stored)| stored == key);
            if !shown {
                model.insert(key.clone(), value.clone());
            }
        }
    }
    Ok(Value::Object(model))
}

/// A stored definition as the JSON the dialog edits.
pub fn model_to_json(model: &Value) -> String {
    let mut config = Map::new();
    for (shown, stored) in SHOWN {
        if let Some(value) = model.get(stored).filter(|v| !v.is_null()) {
            config.insert(shown.into(), value.clone());
        }
    }
    serde_json::to_string_pretty(&Value::Object(config)).unwrap_or_default()
}

#[cfg(test)]
#[path = "tests/model_json.rs"]
mod tests;
