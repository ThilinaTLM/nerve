//! Reading stored JSON against a contract type.
//!
//! The contract runtime (`decode` with zod's issues, package 01.3) does not exist yet, so
//! this checks what serde can: types, required fields and unknown keys. Constraint
//! attributes (lengths, patterns) are checked only where this crate does so itself.
//! Replace the body of [`decode`] with the contract runtime when it lands.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// One problem, in the shape zod reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// `unrecognized_keys`, `invalid_type` and so on.
    pub code: String,
    pub path: Vec<String>,
    pub message: String,
    /// The unknown keys of `unrecognized_keys`.
    pub keys: Vec<String>,
}

impl Issue {
    pub fn custom(path: &[&str], message: impl Into<String>) -> Self {
        Issue {
            code: "custom".into(),
            path: path.iter().map(|part| (*part).to_owned()).collect(),
            message: message.into(),
            keys: Vec::new(),
        }
    }

    /// `path: message`, or the message alone at the root.
    pub fn line(&self) -> String {
        if self.path.is_empty() {
            self.message.clone()
        } else {
            format!("{}: {}", self.path.join("."), self.message)
        }
    }

    pub fn pointer(&self) -> String {
        self.path
            .iter()
            .map(|part| format!("/{}", escape_pointer(part)))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", .0.first().map(Issue::line).unwrap_or_default())]
pub struct Issues(pub Vec<Issue>);

pub fn escape_pointer(part: &str) -> String {
    part.replace('~', "~0").replace('/', "~1")
}

/// Decodes a strict document.
pub fn decode<T: DeserializeOwned + Serialize>(value: &Value) -> Result<T, Issues> {
    let decoded: T = serde_json::from_value(value.clone()).map_err(|error| {
        Issues(vec![Issue {
            code: "invalid_type".into(),
            path: Vec::new(),
            message: error.to_string(),
            keys: Vec::new(),
        }])
    })?;
    let written = serde_json::to_value(&decoded)
        .map_err(|error| Issues(vec![Issue::custom(&[], error.to_string())]))?;
    let mut issues = Vec::new();
    unknown_keys(value, &written, &mut Vec::new(), &mut issues);
    if issues.is_empty() {
        Ok(decoded)
    } else {
        Err(Issues(issues))
    }
}

/// The value as the contract type writes it: declared key order, unknown keys refused.
pub fn normalize<T: DeserializeOwned + Serialize>(value: &Value) -> Result<Value, Issues> {
    let decoded: T = decode(value)?;
    serde_json::to_value(&decoded)
        .map_err(|error| Issues(vec![Issue::custom(&[], error.to_string())]))
}

/// Keys of `read` that decoding dropped.
fn unknown_keys(read: &Value, written: &Value, path: &mut Vec<String>, issues: &mut Vec<Issue>) {
    match (read, written) {
        (Value::Object(read), Value::Object(written)) => {
            let unknown: Vec<String> = read
                .iter()
                // An explicit null may be dropped by an optional field.
                .filter(|(key, value)| !written.contains_key(*key) && !value.is_null())
                .map(|(key, _)| key.clone())
                .collect();
            if !unknown.is_empty() {
                let listed: Vec<String> = unknown.iter().map(|key| format!("\"{key}\"")).collect();
                let plural = if unknown.len() > 1 { "s" } else { "" };
                issues.push(Issue {
                    code: "unrecognized_keys".into(),
                    path: path.clone(),
                    message: format!("Unrecognized key{plural}: {}", listed.join(", ")),
                    keys: unknown,
                });
            }
            for (key, value) in read {
                if let Some(other) = written.get(key) {
                    path.push(key.clone());
                    unknown_keys(value, other, path, issues);
                    path.pop();
                }
            }
        }
        (Value::Array(read), Value::Array(written)) => {
            for (index, (value, other)) in read.iter().zip(written).enumerate() {
                path.push(index.to_string());
                unknown_keys(value, other, path, issues);
                path.pop();
            }
        }
        _ => {}
    }
}
