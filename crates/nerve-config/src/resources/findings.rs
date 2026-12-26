//! Gathering the problems of one file into its resource and deriving the state.

use std::collections::HashSet;

use indexmap::IndexMap;
use serde_json::{Value, json};

/// The user's decision a resource waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    /// `trust` or `consent`.
    pub kind: &'static str,
    pub place: &'static str,
}

impl Approval {
    pub fn trust(place: &'static str) -> Self {
        Self {
            kind: "trust",
            place,
        }
    }

    fn to_json(&self) -> Value {
        json!({"kind": self.kind, "where": self.place})
    }

    /// Why a waiting resource is not used.
    pub fn waiting(&self) -> Value {
        warning(
            "needs-review",
            format!(
                "Valid, but not used until the user approves it in {}. You cannot approve it; tell the user.",
                self.place
            ),
        )
    }

    fn kept(&self) -> Value {
        warning(
            "needs-review",
            format!(
                "The changed file waits for the user to approve it in {}; until then the version the user last approved stays in effect (after a restart, none). You cannot approve it; tell the user.",
                self.place
            ),
        )
    }

    pub fn declined(&self) -> Value {
        warning(
            "declined",
            format!(
                "The user declined this, so it is not used. Mention it only if it matters for the task; do not ask the user to reverse it. They can change it in {}.",
                self.place
            ),
        )
    }
}

pub(super) fn warning(code: &str, message: String) -> Value {
    json!({"level": "warning", "code": code, "message": message})
}

/// One problem of one file.
#[derive(Debug, Clone, Default)]
pub struct Finding {
    pub kind: &'static str,
    pub id: String,
    pub scope: String,
    pub path: Option<String>,
    pub diagnostic: Option<Value>,
    pub approval: Option<Approval>,
    /// With `approval`: the user declined it, so nobody needs to act.
    pub declined: bool,
    pub previous_version_active: bool,
}

/// One resource per file.
pub fn resources_from_findings(findings: impl IntoIterator<Item = Finding>) -> Vec<Value> {
    let mut files: IndexMap<String, (Value, bool)> = IndexMap::new();
    let mut seen = HashSet::new();
    for finding in findings {
        let path = finding.path.clone().unwrap_or_default();
        let key = [finding.kind, &finding.scope, &finding.id, &path].join("\0");
        let (resource, declined) = files.entry(key.clone()).or_insert_with(|| {
            let mut resource = json!({
                "kind": finding.kind,
                "id": finding.id,
                "scope": finding.scope,
            });
            if let Some(path) = finding.path.as_ref().filter(|path| !path.is_empty()) {
                resource["path"] = path.clone().into();
            }
            resource["state"] = "active".into();
            resource["diagnostics"] = json!([]);
            (resource, false)
        });
        if finding.previous_version_active {
            resource["previousVersionActive"] = true.into();
        }
        let mut added = Vec::new();
        if let Some(approval) = &finding.approval
            && resource.get("approval").is_none()
        {
            resource["approval"] = approval.to_json();
            *declined = finding.declined;
            added.push(if finding.declined {
                approval.declined()
            } else if resource["previousVersionActive"] == true {
                approval.kept()
            } else {
                approval.waiting()
            });
        }
        if let Some(diagnostic) = finding.diagnostic {
            let identity = [
                &key,
                &diagnostic["code"].to_string(),
                &diagnostic["pointer"].to_string(),
                &diagnostic["message"].to_string(),
            ]
            .map(String::as_str)
            .join("\0");
            if seen.insert(identity) {
                added.push(diagnostic);
            }
        }
        if let Some(diagnostics) = resource["diagnostics"].as_array_mut() {
            diagnostics.extend(added);
        }
    }
    files
        .into_values()
        .map(|(mut resource, declined)| {
            let broken = resource["diagnostics"]
                .as_array()
                .is_some_and(|all| all.iter().any(|d| d["level"] == "error"));
            // A kept previous version is what is in effect, so the resource stays active.
            if broken && resource["previousVersionActive"] != true {
                resource["state"] = "invalid".into();
            } else if !broken && resource.get("approval").is_some() {
                let state = if declined { "declined" } else { "needs_review" };
                resource["state"] = state.into();
            }
            resource
        })
        .collect()
}

/// Whether the user should be told: broken, or waiting for their decision.
pub fn needs_attention(resource: &Value) -> bool {
    matches!(
        resource["state"].as_str(),
        Some("invalid" | "incompatible" | "needs_review")
    ) || resource["diagnostics"]
        .as_array()
        .is_some_and(|all| all.iter().any(|d| d["level"] == "error"))
}
