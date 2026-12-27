//! Suggestion Markdown files: parsing, writing and the project file type.

use nerve_compat::json::WholeNumber as _;
use std::path::Path;

use nerve_compat::{number, text, utf16};
use nerve_config::project::{ProjectType, Unusable};
use nerve_contracts::FileDiagnostic;
use nerve_contracts::{
    PromptSuggestionCreateParams, PromptSuggestionSourceKind as Kind, PromptSuggestionWhen,
    TrustedResourceKind,
};
use saphyr::LoadableYamlNode as _;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::types::Definition;

const NAME_MAX: usize = 64;
const LABEL_MAX: usize = 80;
const DESCRIPTION_MAX: usize = 1024;
const PROMPT_MAX: usize = 100_000;
const FRONTMATTER_KEYS: [&str; 7] = [
    "name",
    "label",
    "description",
    "order",
    "enabled",
    "when",
    "enable-js",
];
const WHEN_KEYS: [&str; 8] = [
    "gitDirty",
    "hasRepos",
    "githubAuthenticated",
    "gitAhead",
    "gitBehind",
    "onBaseBranch",
    "hasPullRequest",
    "permissionRuleSets",
];

pub(super) struct Source<'a> {
    pub kind: Kind,
    pub project_id: Option<&'a str>,
}

pub(super) fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn diagnostic(
    level: &str,
    code: &str,
    message: String,
    path: &str,
) -> Option<FileDiagnostic> {
    serde_json::from_value(
        json!({ "level": level, "code": code, "message": message, "path": path }),
    )
    .ok()
}

fn json_of(yaml: &saphyr::Yaml) -> Result<Value, String> {
    if let Some(mapping) = yaml.as_mapping() {
        let mut object = Map::new();
        for (key, value) in mapping {
            let key = key.as_str().ok_or("Mapping keys must be strings")?;
            object.insert(key.to_owned(), json_of(value)?);
        }
        return Ok(Value::Object(object));
    }
    if let Some(sequence) = yaml.as_sequence() {
        return sequence.iter().map(json_of).collect();
    }
    Ok(if yaml.is_null() {
        Value::Null
    } else if let Some(value) = yaml.as_bool() {
        value.into()
    } else if let Some(value) = yaml.as_integer() {
        value.into()
    } else if let Some(value) = yaml.as_floating_point() {
        json!(value)
    } else if let Some(value) = yaml.as_str() {
        value.into()
    } else {
        Value::Null
    })
}

/// Splits a file into its frontmatter and trimmed body; no block means none.
fn frontmatter(raw: &str) -> Result<(Map<String, Value>, String), String> {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let end = normalized
        .starts_with("---")
        .then(|| normalized[3..].find("\n---").map(|at| at + 3))
        .flatten();
    let Some(end) = end else {
        return Ok((Map::new(), normalized));
    };
    let yaml = normalized.get(4..end).unwrap_or_default();
    let body = text::trim(&normalized[end + 4..]).to_owned();
    let documents = saphyr::Yaml::load_from_str(yaml).map_err(|error| error.to_string())?;
    if documents.len() > 1 {
        return Err("Source contains multiple documents".to_owned());
    }
    let fields = match documents.first().map(json_of).transpose()? {
        Some(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    Ok((fields, body))
}

fn trimmed<'a>(fields: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    let value = text::trim(fields.get(key)?.as_str()?);
    (!value.is_empty()).then_some(value)
}

fn name_errors(name: &str) -> Vec<String> {
    let mut errors = Vec::new();
    if name.is_empty() {
        errors.push("name is required".to_owned());
    }
    let length = utf16::len(name);
    if length > NAME_MAX {
        errors.push(format!("name exceeds {NAME_MAX} characters ({length})"));
    }
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        errors.push(
            "name contains invalid characters (must be lowercase a-z, 0-9, hyphens only)"
                .to_owned(),
        );
    }
    if name.starts_with('-') || name.ends_with('-') {
        errors.push("name must not start or end with a hyphen".to_owned());
    }
    if name.contains("--") {
        errors.push("name must not contain consecutive hyphens".to_owned());
    }
    errors
}

fn title_from_name(name: &str) -> String {
    let words: Vec<String> = name
        .split('-')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            let first = chars.next().map(|c| c.to_uppercase().to_string());
            format!("{}{}", first.unwrap_or_default(), chars.as_str())
        })
        .collect();
    words.join(" ")
}

fn parse_when(value: Option<&Value>) -> Result<PromptSuggestionWhen, String> {
    let value = match value {
        None | Some(Value::Null) => return Ok(PromptSuggestionWhen::default()),
        Some(value) => value,
    };
    let Value::Object(fields) = value else {
        return Err("Invalid input: expected object".to_owned());
    };
    if let Some(key) = fields.keys().find(|key| !WHEN_KEYS.contains(&key.as_str())) {
        return Err(format!("Unrecognized key: \"{key}\""));
    }
    let when: PromptSuggestionWhen =
        serde_json::from_value(value.clone()).map_err(|error| error.to_string())?;
    let empty = when
        .permission_rule_sets
        .iter()
        .flatten()
        .any(String::is_empty);
    if empty {
        return Err("Too small: expected string to have >=1 characters".to_owned());
    }
    Ok(when)
}

/// `enable.js` is the older spelling of `enable-js`.
fn enable_js(fields: &Map<String, Value>) -> Option<String> {
    let code = match fields.get("enable-js").and_then(Value::as_str) {
        Some(code) => code,
        None => fields.get("enable")?.get("js")?.as_str()?,
    };
    let code = text::trim(code);
    (!code.is_empty()).then(|| code.to_owned())
}

/// `digest` is of the file's bytes, which a trust decision names; else of `raw`.
pub(super) fn parse_suggestion(
    source: &Source<'_>,
    path: &str,
    raw: &str,
    digest: Option<String>,
) -> (Option<Definition>, Vec<FileDiagnostic>) {
    let mut diagnostics = Vec::new();
    let mut report = |code: &str, message: String| {
        diagnostics.extend(diagnostic("error", code, message, path));
    };
    let (fields, body) = match frontmatter(raw) {
        Ok(parsed) => parsed,
        Err(error) => {
            report("parse-failed", error);
            return (None, diagnostics);
        }
    };
    let mut invalid = false;
    let mut reject = |message: String| {
        invalid = true;
        report("invalid-metadata", message);
    };
    if utf16::len(raw) > PROMPT_MAX + 10_000 {
        reject("suggestion file exceeds the supported size".to_owned());
        return (None, diagnostics);
    }
    let fallback = Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let fallback = match fallback.len().checked_sub(3) {
        Some(end) if fallback[end..].eq_ignore_ascii_case(".md") => &fallback[..end],
        _ => &fallback,
    };
    let name = trimmed(&fields, "name").unwrap_or(fallback).to_owned();
    for message in name_errors(&name) {
        reject(message);
    }
    let label = trimmed(&fields, "label").map_or_else(|| title_from_name(&name), str::to_owned);
    let too_long = |what: &str, value: &str, max: usize| {
        let length = utf16::len(value);
        (length > max).then(|| format!("{what} exceeds {max} characters ({length})"))
    };
    if let Some(message) = too_long("label", &label, LABEL_MAX) {
        reject(message);
    }
    let description = trimmed(&fields, "description").map(str::to_owned);
    if let Some(message) = description
        .as_deref()
        .and_then(|d| too_long("description", d, DESCRIPTION_MAX))
    {
        reject(message);
    }
    let prompt = text::trim(&body).to_owned();
    if prompt.is_empty() {
        reject("prompt body is required".to_owned());
    } else if let Some(message) = too_long("prompt", &prompt, PROMPT_MAX) {
        reject(message);
    }
    let order = fields
        .get("order")
        .and_then(Value::as_f64)
        .filter(|order| order.is_finite())
        .unwrap_or(100.0);
    let enabled = fields.get("enabled") != Some(&Value::Bool(false));
    let when = match parse_when(fields.get("when")) {
        Ok(when) => when,
        Err(error) => {
            reject(format!("invalid when metadata: {error}"));
            PromptSuggestionWhen::default()
        }
    };
    if invalid {
        return (None, diagnostics);
    }
    let hash = digest.unwrap_or_else(|| sha256(raw.as_bytes()));
    let kind = source.kind.as_str();
    let mut id = sha256(format!("{kind}\0{path}\0{name}").as_bytes());
    id.truncate(24);
    let definition = Definition {
        id,
        definition_key: match source.project_id {
            Some(project) if source.kind == Kind::Project => format!("project:{project}:{name}"),
            _ => format!("user:{name}"),
        },
        trust_id: Some(sha256(format!("{kind}\0{path}\0{name}\0{hash}").as_bytes())),
        predicate_hash: Some(hash),
        label,
        description,
        prompt,
        order,
        default_enabled: enabled,
        enabled,
        user_enabled: None,
        project_enabled: None,
        when,
        enable_js: enable_js(&fields),
        kind: source.kind,
        path: path.to_owned(),
        project_id: source.project_id.map(str::to_owned),
        builtin: None,
        name,
    };
    (Some(definition), diagnostics)
}

/// Whether YAML's core schema reads the plain text as something other than a string.
fn resolves_as_other(value: &str) -> bool {
    let digits =
        |text: &str, radix: u32| !text.is_empty() && text.chars().all(|c| c.is_digit(radix));
    let unsigned = value.strip_prefix(['-', '+']).unwrap_or(value);
    let (mantissa, exponent) = match unsigned.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (unsigned, None),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let decimal = (digits(whole, 10) && (fraction.is_empty() || digits(fraction, 10))
        || whole.is_empty() && digits(fraction, 10))
        && exponent.is_none_or(|e| digits(e.strip_prefix(['-', '+']).unwrap_or(e), 10));
    decimal
        || value
            .strip_prefix("0x")
            .is_some_and(|rest| digits(rest, 16))
        || value.strip_prefix("0o").is_some_and(|rest| digits(rest, 8))
        || matches!(unsigned, ".inf" | ".Inf" | ".INF")
        || matches!(
            value,
            "" | "~"
                | "null"
                | "Null"
                | "NULL"
                | "true"
                | "True"
                | "TRUE"
                | "false"
                | "False"
                | "FALSE"
                | ".nan"
                | ".NaN"
                | ".NAN"
        )
}

/// A string as the JavaScript `yaml` library writes it: plain when that reads back the
/// same, else quoted.
fn scalar(value: &Value) -> String {
    if let Value::String(value) = value {
        let spaced = |first: char, second: char| {
            value
                .as_bytes()
                .windows(2)
                .any(|pair| pair == [first as u8, second as u8])
        };
        let mut start = value.chars();
        let indicator = match start.next() {
            Some('?' | '-') => matches!(start.next(), None | Some(' ' | '\t')),
            Some(first) => "\t ,[]{}#&*!|>'\"%@`".contains(first),
            None => true,
        };
        let plain = !indicator
            && !spaced(':', ' ')
            && !spaced(':', '\t')
            && !spaced(' ', '#')
            && !spaced('\t', '#')
            && !value.ends_with([' ', '\t', ':'])
            && !value.chars().any(char::is_control)
            && !resolves_as_other(value);
        if plain {
            return value.clone();
        }
        let single =
            value.contains('"') && !value.contains('\'') && !value.chars().any(char::is_control);
        if single {
            return format!("'{value}'");
        }
    }
    match value {
        Value::Number(n) => n
            .as_f64()
            .map_or_else(|| n.to_string(), number::to_js_string),
        other => other.to_string(),
    }
}

/// The file of `frontmatter` (in key order) and `body`.
fn render(fields: &[(String, Value)], body: &str) -> String {
    let lines: Vec<String> = fields
        .iter()
        .map(|(key, value)| format!("{key}: {}", scalar(value)))
        .collect();
    format!("---\n{}\n---\n\n{}\n", lines.join("\n"), text::trim(body))
}

pub(super) fn serialize_new(request: &PromptSuggestionCreateParams) -> String {
    let mut fields = vec![
        ("schemaVersion".to_owned(), json!(2)),
        ("name".to_owned(), json!(request.name)),
        ("label".to_owned(), json!(request.label)),
    ];
    if let Some(description) = request.description.as_deref().filter(|d| !d.is_empty()) {
        fields.push(("description".to_owned(), json!(description)));
    }
    fields.push(("order".to_owned(), json!(100)));
    render(&fields, &request.prompt)
}

/// The versioned project file `suggestions/<name>.md`.
pub(super) struct SuggestionFile {
    id: String,
    label: String,
    reset: String,
    path: String,
    filename: String,
}

impl SuggestionFile {
    pub fn new(filename: &str) -> Result<Self, Unusable> {
        let valid = !filename.starts_with('.')
            && !filename.contains(['/', '\\'])
            && filename.to_lowercase().ends_with(".md")
            && filename.len() > 3;
        if !valid {
            return Err(Unusable("Invalid suggestion filename".to_owned()));
        }
        Ok(Self {
            id: format!("prompt-suggestion:{filename}"),
            label: format!("Prompt suggestion: {filename}"),
            reset: format!("Quarantine {filename}; this suggestion will no longer be active."),
            path: format!("suggestions/{filename}"),
            filename: filename.to_owned(),
        })
    }
}

impl ProjectType for SuggestionFile {
    fn id(&self) -> &str {
        &self.id
    }
    fn label(&self) -> &str {
        &self.label
    }
    fn reset_description(&self) -> &str {
        &self.reset
    }
    fn fallback_description(&self) -> Option<&str> {
        Some("This suggestion is omitted; other suggestions remain available.")
    }
    fn path(&self) -> &str {
        &self.path
    }
    fn current_version(&self) -> u64 {
        2
    }
    fn version(&self) -> (&str, u64) {
        ("schemaVersion", 1)
    }
    fn trust_kind(&self) -> Option<TrustedResourceKind> {
        Some(TrustedResourceKind::PromptSuggestion)
    }

    fn decode(&self, raw: &str) -> Result<Value, Unusable> {
        if utf16::len(raw) > PROMPT_MAX + 10_000 {
            return Err(Unusable("Suggestion exceeds the supported size".to_owned()));
        }
        let (mut fields, body) = frontmatter(raw).map_err(Unusable)?;
        let version = fields
            .shift_remove("schemaVersion")
            .unwrap_or_else(|| json!(1));
        Ok(json!({ "schemaVersion": version, "frontmatter": fields, "body": body }))
    }

    /// Version 1 spelled `enable-js` as `enable.js`.
    fn migrate(&self, _version: u64, mut value: Value) -> Result<Value, Unusable> {
        let Some(fields) = value["frontmatter"].as_object_mut() else {
            return Err(Unusable("Invalid suggestion".to_owned()));
        };
        if let Some(enable) = fields.shift_remove("enable") {
            let code = enable
                .as_object()
                .filter(|enable| enable.len() == 1)
                .and_then(|enable| enable.get("js")?.as_str())
                .ok_or_else(|| Unusable("Invalid suggestion predicate".to_owned()))?;
            if fields
                .get("enable-js")
                .is_some_and(|other| other.as_str() != Some(code))
            {
                return Err(Unusable("Conflicting suggestion predicates".to_owned()));
            }
            fields.insert("enable-js".to_owned(), code.into());
        }
        value["schemaVersion"] = json!(2);
        Ok(value)
    }

    fn validate(&self, value: &Value) -> Result<Value, Unusable> {
        let invalid = |message: &str| Unusable(message.to_owned());
        let (Some(fields), Some(body), Some(2)) = (
            value["frontmatter"].as_object(),
            value["body"].as_str(),
            value["schemaVersion"].whole_u64(),
        ) else {
            return Err(invalid("Invalid suggestion"));
        };
        for (key, field) in fields {
            let typed = match key.as_str() {
                "order" => field.is_number(),
                "enabled" => field.is_boolean(),
                "when" => field.is_object(),
                _ => field.is_string(),
            };
            if !FRONTMATTER_KEYS.contains(&key.as_str()) || !typed {
                return Err(Unusable(format!("Invalid suggestion field: {key}")));
            }
        }
        let source = Source {
            kind: Kind::Project,
            project_id: Some("validation"),
        };
        let text = self
            .encode(value)
            .map_err(|error| Unusable(error.to_string()))?;
        let (definition, issues) = parse_suggestion(&source, &self.filename, &text, None);
        if definition.is_none() {
            let messages: Vec<String> = issues.into_iter().map(|issue| issue.message).collect();
            return Err(Unusable(messages.join("; ")));
        }
        Ok(json!({ "schemaVersion": 2, "frontmatter": fields, "body": body }))
    }

    fn encode(&self, value: &Value) -> nerve_config::error::Result<String> {
        let mut fields: Vec<(String, Value)> = value["frontmatter"]
            .as_object()
            .map(|fields| fields.clone().into_iter().collect())
            .unwrap_or_default();
        fields.push(("schemaVersion".to_owned(), json!(2)));
        Ok(render(&fields, value["body"].as_str().unwrap_or_default()))
    }

    fn fallback(&self) -> Value {
        Value::Null
    }

    fn reset(&self) -> Option<Value> {
        None
    }
}
