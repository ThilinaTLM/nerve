//! The fields of one server's entry, and the entry they describe (the web's
//! `mcp-form.ts`). A secret value goes to the credential vault through the
//! save request; the entry only ever holds its `${secret:<name>}` reference.

use std::collections::HashSet;
use std::fmt;

use serde_json::{Map, Value};

/// One entry of `mcp.json` as written; the map keeps the file's key order.
pub type Entry = Map<String, Value>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Transport {
    #[default]
    Stdio,
    Http,
}

/// An env variable or header; a secret one is stored in the vault.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct KeyValue {
    pub key: String,
    pub value: String,
    pub secret: bool,
    /// The vault name a stored secret is referenced by; kept so editing never
    /// renames it.
    pub secret_name: Option<String>,
    /// A value is already stored; a blank field keeps it.
    pub stored: bool,
}

/// A secret's value never reaches a log.
impl fmt::Debug for KeyValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyValue")
            .field("key", &self.key)
            .field("value", &if self.secret { "<secret>" } else { &self.value })
            .field("secret", &self.secret)
            .field("secret_name", &self.secret_name)
            .field("stored", &self.stored)
            .finish()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormValues {
    pub name: String,
    pub transport: Transport,
    pub command: String,
    /// One argument per line.
    pub args: String,
    pub cwd: String,
    pub env: Vec<KeyValue>,
    pub url: String,
    pub headers: Vec<KeyValue>,
    /// Seconds.
    pub timeout: String,
    pub description: String,
    /// The entry's own `enabled`, kept as written; Settings never writes it.
    pub enabled: Option<bool>,
}

/// What a save sends.
#[derive(Clone, PartialEq)]
pub struct Submission {
    pub name: String,
    pub entry: Entry,
    /// Secret values typed in the form, by vault name.
    pub secrets: Map<String, Value>,
}

impl fmt::Debug for Submission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Submission")
            .field("name", &self.name)
            .field("secrets", &self.secrets.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// The vault name of a value that is exactly `${secret:<name>}`.
fn secret_reference(value: &str) -> Option<&str> {
    let name = value.strip_prefix("${secret:")?.strip_suffix('}')?;
    (!name.is_empty() && name.chars().all(name_char)).then_some(name)
}

fn text(entry: &Entry, key: &str) -> String {
    entry
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn rows_of(values: Option<&Value>, secrets: &[(String, bool)]) -> Vec<KeyValue> {
    let Some(values) = values.and_then(Value::as_object) else {
        return Vec::new();
    };
    values
        .iter()
        .map(|(key, value)| {
            let value = value.as_str().unwrap_or_default();
            match secret_reference(value) {
                Some(name) => KeyValue {
                    key: key.clone(),
                    value: String::new(),
                    secret: true,
                    secret_name: Some(name.to_string()),
                    stored: secrets.iter().any(|(n, set)| n == name && *set),
                },
                None => KeyValue {
                    key: key.clone(),
                    value: value.to_string(),
                    ..KeyValue::default()
                },
            }
        })
        .collect()
}

/// The form for an entry as written. `secrets` says which referenced secrets
/// have a value.
pub fn form_from_entry(name: &str, entry: &Entry, secrets: &[(String, bool)]) -> FormValues {
    let command = text(entry, "command");
    let url = text(entry, "url");
    let http = text(entry, "type") == "http" || (command.is_empty() && !url.is_empty());
    let args = entry
        .get("args")
        .and_then(Value::as_array)
        .map(|args| {
            args.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    FormValues {
        name: name.to_string(),
        transport: if http {
            Transport::Http
        } else {
            Transport::Stdio
        },
        command,
        args,
        cwd: text(entry, "cwd"),
        env: rows_of(entry.get("env"), secrets),
        url,
        headers: rows_of(entry.get("headers"), secrets),
        timeout: entry
            .get("timeout")
            .and_then(Value::as_number)
            .map(|n| match n.as_f64() {
                Some(n) if n.fract() == 0. => format!("{n:.0}"),
                _ => n.to_string(),
            })
            .unwrap_or_default(),
        description: text(entry, "description"),
        enabled: entry.get("enabled").and_then(Value::as_bool),
    }
}

/// `server_KEY` reduced to what a secret name allows.
pub fn secret_name_for(server: &str, key: &str) -> String {
    let mut out = String::new();
    let mut replaced = false;
    for c in format!("{server}_{key}").chars() {
        if name_char(c) {
            out.push(c);
            replaced = false;
        } else if !replaced {
            out.push('_');
            replaced = true;
        }
    }
    out.truncate(64);
    if out.is_empty() {
        "secret".to_string()
    } else {
        out
    }
}

fn record_of(rows: &[KeyValue], server: &str, secrets: &mut Map<String, Value>) -> Option<Value> {
    let mut record = Map::new();
    for row in rows {
        let key = row.key.trim();
        if key.is_empty() {
            continue;
        }
        let value = if row.secret {
            let name = row
                .secret_name
                .clone()
                .unwrap_or_else(|| secret_name_for(server, key));
            if !row.value.is_empty() {
                secrets.insert(name.clone(), row.value.clone().into());
            }
            format!("${{secret:{name}}}")
        } else {
            row.value.clone()
        };
        record.insert(key.to_string(), value.into());
    }
    (!record.is_empty()).then_some(Value::Object(record))
}

/// The entry the form describes. Not validated: see [`validate`].
pub fn entry_from_form(form: &FormValues) -> Submission {
    let name = form.name.trim().to_string();
    let mut secrets = Map::new();
    let mut entry = Entry::new();
    let mut set = |key: &str, value: Value| {
        entry.insert(key.to_string(), value);
    };
    match form.transport {
        Transport::Http => {
            set("type", "http".into());
            set("url", form.url.trim().into());
            if let Some(headers) = record_of(&form.headers, &name, &mut secrets) {
                set("headers", headers);
            }
        }
        Transport::Stdio => {
            set("command", form.command.trim().into());
            let args: Vec<Value> = form
                .args
                .split('\n')
                .filter(|line| !line.trim().is_empty())
                .map(Value::from)
                .collect();
            if !args.is_empty() {
                set("args", args.into());
            }
            if !form.cwd.trim().is_empty() {
                set("cwd", form.cwd.trim().into());
            }
            if let Some(env) = record_of(&form.env, &name, &mut secrets) {
                set("env", env);
            }
        }
    }
    if let Ok(timeout) = form.timeout.trim().parse::<f64>()
        && timeout.is_finite()
    {
        let number = if timeout.fract() == 0. && timeout.abs() < 1e15 {
            Value::from(timeout as i64)
        } else {
            Value::from(timeout)
        };
        set("timeout", number);
    }
    if !form.description.trim().is_empty() {
        set("description", form.description.trim().into());
    }
    if let Some(enabled) = form.enabled {
        set("enabled", enabled.into());
    }
    Submission {
        name,
        entry,
        secrets,
    }
}

/// What blocks saving, in the user's words; the server validates the rest.
pub fn validate(form: &FormValues) -> Option<String> {
    let name = form.name.trim();
    let http = form.transport == Transport::Http;
    if name.is_empty() {
        return Some("Enter a name.".into());
    }
    if !name.chars().all(name_char) || name.len() > 64 {
        return Some("Use letters, digits, - and _ in the name (up to 64).".into());
    }
    if !http && form.command.trim().is_empty() {
        return Some("Enter the command to run.".into());
    }
    if http && form.url.trim().is_empty() {
        return Some("Enter the URL.".into());
    }
    let timeout = form.timeout.trim();
    if !timeout.is_empty() && !timeout.parse::<f64>().is_ok_and(|n| n > 0.) {
        return Some("The timeout is a number of seconds.".into());
    }
    let rows = if http { &form.headers } else { &form.env };
    let mut keys = HashSet::new();
    if !rows
        .iter()
        .map(|row| row.key.trim())
        .filter(|key| !key.is_empty())
        .all(|key| keys.insert(key))
    {
        let noun = if http { "header" } else { "variable" };
        return Some(format!("Each {noun} can be set once."));
    }
    None
}

/// The entry as the file holds it, for JSON mode.
pub fn entry_json(entry: &Entry) -> String {
    serde_json::to_string_pretty(entry).unwrap_or_default()
}

/// Puts values typed earlier back into the secret rows they belong to (after a
/// trip through JSON).
pub fn with_secret_values(mut form: FormValues, values: &Map<String, Value>) -> FormValues {
    for row in form.env.iter_mut().chain(form.headers.iter_mut()) {
        if let Some(value) = row
            .secret_name
            .as_ref()
            .filter(|_| row.secret)
            .and_then(|name| values.get(name))
            .and_then(Value::as_str)
        {
            row.value = value.to_string();
        }
    }
    form
}

#[cfg(test)]
#[path = "tests/form.rs"]
mod tests;
