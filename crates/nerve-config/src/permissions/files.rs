//! Reading and validating permission files: overlays and rule sets. The one place a file is
//! validated. Port of `permission-files.ts`.

use std::path::{Path, PathBuf};

use nerve_contracts::{PermissionOverlayDocument, PermissionRuleSet};
use serde::Serialize;
use serde_json::{Value, json};

use crate::project::types::{check_overlay_origin, project_overlay};
use crate::schema::{self, Issues};

const MAX_ISSUES: usize = 5;

/// A permission file as read from disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileContent {
    Missing,
    Bytes(Vec<u8>),
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Identity {
    /// `user`, `project` or `conversation`.
    pub scope: &'static str,
    /// `permissions.json` or `rule-set:<id>`.
    pub document: String,
    /// `permission-overlay` or `rule-set`.
    pub kind: &'static str,
}

/// How one permission file fared in a check or a reload.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileReport {
    pub path: PathBuf,
    #[serde(flatten)]
    pub identity: Identity,
    /// Empty when the file is valid or absent.
    pub diagnostics: Vec<Value>,
    /// Digest of the bytes on disk; absent when there is no file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_digest: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub exists: bool,
    /// Id and enabled state of a rule set that parsed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_set: Option<Value>,
    /// The file on disk does not apply, so the version loaded before stays in force.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub previous_version_active: bool,
}

/// What a valid file contributes. A missing file is valid and contributes nothing.
#[derive(Debug, Clone, Default)]
pub struct Parsed {
    pub overlay: Option<PermissionOverlayDocument>,
    pub rule_set: Option<PermissionRuleSet>,
}

pub fn rule_set_dir(home: &Path) -> PathBuf {
    home.join("config").join("rule-sets")
}

pub async fn read_file(path: &Path) -> FileContent {
    match tokio::fs::read(path).await {
        Ok(bytes) => FileContent::Bytes(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileContent::Missing,
        Err(error) => FileContent::Error(error.to_string()),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The id a rule-set file is named after.
pub fn file_id(path: &Path) -> String {
    let name = file_name(path);
    name.strip_suffix(".json").unwrap_or(&name).to_owned()
}

/// Which file a path is, from where it lies under the home.
pub fn identify(home: &Path, path: &Path) -> Identity {
    if path.starts_with(rule_set_dir(home)) {
        return Identity {
            scope: "user",
            document: format!("rule-set:{}", file_id(path)),
            kind: "rule-set",
        };
    }
    let scope = if path.starts_with(home.join("config")) {
        "user"
    } else if path.starts_with(home.join("data").join("conversations")) {
        "conversation"
    } else {
        "project"
    };
    Identity {
        scope,
        document: file_name(path),
        kind: "permission-overlay",
    }
}

fn problem(code: &str, message: String) -> Value {
    json!({"level": "error", "code": code, "message": message})
}

fn problems(issues: &Issues) -> Vec<Value> {
    let mut shown: Vec<Value> = issues
        .0
        .iter()
        .take(MAX_ISSUES)
        .map(|issue| {
            let code = if issue.code == "unrecognized_keys" {
                "unknown-field"
            } else {
                "invalid-value"
            };
            let mut shown = problem(code, issue.message.clone());
            if !issue.path.is_empty() {
                shown["pointer"] = issue.pointer().into();
            }
            shown
        })
        .collect();
    let more = issues.0.len().saturating_sub(MAX_ISSUES);
    if more > 0
        && let Some(last) = shown.last_mut()
    {
        let message = last["message"].as_str().unwrap_or_default();
        last["message"] = format!("{message} (and {more} more problems)").into();
    }
    shown
}

fn overlay(scope: &str, value: &Value) -> Result<PermissionOverlayDocument, Vec<Value>> {
    let mut document = if scope == "project" {
        project_overlay(value).map_err(|issues| problems(&issues))?
    } else {
        let document = schema::normalize::<PermissionOverlayDocument>(value)
            .map_err(|issues| problems(&issues))?;
        check_overlay_origin(scope, &document).map_err(|issues| problems(&issues))?;
        document
    };
    if let Some(fields) = document.as_object_mut() {
        fields.shift_remove("version");
    }
    schema::decode(&document).map_err(|issues| problems(&issues))
}

/// Validates a file, reporting what is wrong with it.
pub fn parse(identity: &Identity, content: &FileContent) -> Result<Parsed, Vec<Value>> {
    let bytes = match content {
        FileContent::Missing => return Ok(Parsed::default()),
        FileContent::Error(message) => {
            let message = format!("Could not be read: {message}");
            return Err(vec![problem("io-error", message)]);
        }
        FileContent::Bytes(bytes) => bytes,
    };
    let value = nerve_compat::json::parse(&String::from_utf8_lossy(bytes)).map_err(|error| {
        vec![problem(
            "malformed-json",
            format!("Not valid JSON: {error}"),
        )]
    })?;
    if identity.kind == "rule-set" {
        let rule_set = schema::decode(&value).map_err(|issues| problems(&issues))?;
        return Ok(Parsed {
            rule_set: Some(rule_set),
            ..Parsed::default()
        });
    }
    Ok(Parsed {
        overlay: Some(overlay(identity.scope, &value)?),
        ..Parsed::default()
    })
}

#[cfg(test)]
#[path = "tests/files.rs"]
mod tests;
