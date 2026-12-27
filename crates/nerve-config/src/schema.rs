//! Reading stored JSON against a contract type, with this crate's issue shape.
//!
//! Checks that contracts mark as written by hand (`#[contract(custom)]`) are `nerve-protocol`'s
//! and run once that crate provides them.

use nerve_contracts::Contract;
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

/// Checks a document as its contract says and reads it.
pub fn decode<T: Contract + DeserializeOwned>(value: &Value) -> Result<T, Issues> {
    nerve_contracts::decode(value).map_err(issues_of)
}

/// The value as the contract writes it: defaults filled in, declared key order.
pub fn normalize<T: Contract + DeserializeOwned>(value: &Value) -> Result<Value, Issues> {
    nerve_contracts::normalize::<T>(value).map_err(issues_of)
}

fn issues_of(issues: nerve_contracts::Issues) -> Issues {
    let part = |value: &Value| match value {
        Value::String(text) => text.clone(),
        other => nerve_compat::json::stringify_value(other),
    };
    let issue = |issue: &nerve_contracts::Issue| Issue {
        code: issue.code().to_owned(),
        path: issue.path.iter().map(part).collect(),
        message: issue.message.clone(),
        keys: issue.detail.get("keys").map_or_else(Vec::new, |keys| {
            let keys = keys.as_array().into_iter().flatten();
            keys.map(part).collect()
        }),
    };
    Issues(issues.0.iter().map(issue).collect())
}
