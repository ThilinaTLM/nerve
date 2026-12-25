//! Zod's issues, with its key order.

use std::fmt;

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use serde_json::{Map, Value};

/// One issue. Serializes as zod writes it: its own keys, `path`, `message`.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// `code` and the keys that code carries.
    pub detail: Map<String, Value>,
    /// Keys and indices from the root.
    pub path: Vec<Value>,
    pub message: String,
    /// Later checks still run after this issue.
    pub(super) continues: bool,
}

impl Issue {
    pub(super) fn new(detail: Value, message: impl Into<String>) -> Self {
        let Value::Object(detail) = detail else {
            unreachable!("an issue is an object");
        };
        Self {
            detail,
            path: Vec::new(),
            message: message.into(),
            continues: false,
        }
    }

    pub(super) fn continuing(mut self) -> Self {
        self.continues = true;
        self
    }

    pub fn code(&self) -> &str {
        self.detail
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("")
    }

    /// `path.join(".")`.
    pub fn dotted_path(&self) -> String {
        let parts: Vec<String> = self.path.iter().map(plain).collect();
        parts.join(".")
    }
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

impl Serialize for Issue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        for (key, value) in &self.detail {
            map.serialize_entry(key, value)?;
        }
        map.serialize_entry("path", &self.path)?;
        map.serialize_entry("message", &self.message)?;
        map.end()
    }
}

/// Why a value was refused. `Display` is `ZodError.message`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Issues(pub Vec<Issue>);

impl Issues {
    pub(super) fn custom(message: String) -> Self {
        Self(vec![Issue::new(
            serde_json::json!({ "code": "custom" }),
            message,
        )])
    }

    /// `ZodError.flatten()`: `{formErrors, fieldErrors}`, the details of an
    /// HTTP refusal.
    pub fn flatten(&self) -> Value {
        let mut form = Vec::new();
        let mut fields = Map::new();
        for issue in &self.0 {
            let message = Value::String(issue.message.clone());
            let Some(first) = issue.path.first() else {
                form.push(message);
                continue;
            };
            if let Value::Array(messages) = fields
                .entry(plain(first))
                .or_insert_with(|| Value::Array(Vec::new()))
            {
                messages.push(message);
            }
        }
        serde_json::json!({ "formErrors": form, "fieldErrors": fields })
    }

    /// Each issue's path as a JSON pointer, with its message: document
    /// diagnostics.
    pub fn pointers(&self) -> Vec<(String, &str)> {
        self.0
            .iter()
            .map(|issue| {
                let pointer: String = issue
                    .path
                    .iter()
                    .map(|part| format!("/{}", plain(part).replace('~', "~0").replace('/', "~1")))
                    .collect();
                (pointer, issue.message.as_str())
            })
            .collect()
    }

    /// `path: message` of the first issue.
    pub fn first_line(&self) -> String {
        match self.0.first() {
            Some(issue) => format!("{}: {}", issue.dotted_path(), issue.message),
            None => String::new(),
        }
    }
}

impl fmt::Display for Issues {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = nerve_compat::json::stringify_pretty(self).map_err(|_| fmt::Error)?;
        f.write_str(&text)
    }
}

impl std::error::Error for Issues {}
