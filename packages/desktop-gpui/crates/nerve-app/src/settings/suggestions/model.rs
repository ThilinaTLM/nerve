//! What the daemon says about each suggestion and what the page makes of it
//! (the web's `suggestions-view.ts` and the create dialog's rules).

use nerve_client::contracts::TrustState;
use nerve_ui::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::settings::layered::{Layer, Layered, apply_layer_change};

pub const NAME_MAX: usize = 64;
const LABEL_MAX: usize = 80;
const DESCRIPTION_MAX: usize = 1024;
const PROMPT_MAX: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Builtin,
    User,
    Project,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    NeedsReview,
    Trusted,
    Declined,
    NotRequired,
    Stale,
    Missing,
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub definition_key: String,
    pub name: String,
    pub label: String,
    pub description: Option<String>,
    pub path: String,
    pub source_kind: Source,
    pub requires_trust: bool,
    pub status: FileStatus,
    pub default_enabled: bool,
    pub user_enabled: Option<bool>,
    pub project_enabled: Option<bool>,
    pub overridden_by: Option<Source>,
    #[serde(default)]
    pub stale: bool,
    pub condition_summary: Option<String>,
    pub prompt_preview: Option<String>,
}

/// The project's enablement file.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ProjectFile {
    pub digest: Option<String>,
    pub status: FileStatus,
}

impl ProjectFile {
    /// The decision the file has to make, if any.
    pub fn decision(&self) -> Option<TrustState> {
        match self.status {
            FileStatus::NeedsReview => Some(TrustState::NeedsReview),
            FileStatus::Declined => Some(TrustState::Declined),
            FileStatus::Trusted => Some(TrustState::Trusted),
            _ => None,
        }
    }

    /// The daemon ignores an untrusted file, so its column is locked.
    pub fn locks(&self) -> bool {
        matches!(self.status, FileStatus::NeedsReview | FileStatus::Declined)
    }
}

/// What each switch shows: User's value, and the project's (User's while it
/// follows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switches {
    pub user: bool,
    pub project: bool,
    pub project_set: bool,
}

impl Status {
    pub fn switches(&self) -> Switches {
        let user = self.user_enabled.unwrap_or(self.default_enabled);
        Switches {
            user,
            project: self.project_enabled.unwrap_or(user),
            project_set: self.project_enabled.is_some(),
        }
    }

    /// The `promptSuggestion.enabled.update` params a switch change needs, User
    /// first. A project-defined suggestion has no User layer.
    pub fn writes(&self, layer: Layer, next: bool, project_id: Option<&str>) -> Vec<Value> {
        let value = Layered {
            builtin_default: self.default_enabled,
            user: self
                .user_enabled
                .filter(|_| self.source_kind != Source::Project),
            project: self.project_enabled,
        };
        let mut writes = Vec::new();
        apply_layer_change(&value, layer, Some(next), |layer, choice| {
            let mut write = json!({
                "definitionKey": self.definition_key,
                "enabled": choice,
                "scope": "user",
            });
            if layer == Layer::Project {
                let Some(project) = project_id else { return };
                write["scope"] = "project".into();
                write["projectId"] = project.into();
            }
            writes.push(write);
        });
        writes
    }

    /// The decision on the suggestion's file; `None` when it has none.
    pub fn trust_state(&self) -> Option<TrustState> {
        if !self.requires_trust {
            return None;
        }
        match self.status {
            FileStatus::Trusted => Some(TrustState::Trusted),
            FileStatus::Declined => Some(TrustState::Declined),
            FileStatus::NeedsReview | FileStatus::Stale => Some(TrustState::NeedsReview),
            _ => None,
        }
    }

    /// Never reviewed, or changed since: the row asks for a review and has no
    /// switches.
    pub fn awaits_review(&self) -> bool {
        self.trust_state() == Some(TrustState::NeedsReview)
    }

    /// The row's badge: the decision, or "No JS" for a file that needs none.
    pub fn badge(&self) -> (&'static str, &'static str, Tone) {
        match self.trust_state() {
            None => (
                "No JS",
                "Shows on plain conditions; runs no script.",
                Tone::Neutral,
            ),
            Some(TrustState::NeedsReview) => (
                "Needs review",
                if self.status == FileStatus::Stale {
                    "Changed outside Nerve's settings since you decided. Not shown until you \
                     review it."
                } else {
                    "Not shown until you review and trust it."
                },
                Tone::Warning,
            ),
            Some(TrustState::Trusted) => (
                "Trusted",
                "You trusted this exact file. Edits made in Nerve keep it trusted; any other \
                 change asks again.",
                Tone::Success,
            ),
            Some(TrustState::Declined) => (
                "Declined",
                "You declined it, so the suggestion never shows.",
                Tone::Neutral,
            ),
        }
    }

    pub fn matches(&self, query: &str) -> bool {
        let text = format!(
            "{} {} {}",
            self.label,
            self.name,
            self.description.as_deref().unwrap_or("")
        )
        .to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|term| text.contains(term))
    }
}

/// The suggestions of one origin, by label.
pub fn of_source<'a>(statuses: &'a [Status], source: Source, query: &str) -> Vec<&'a Status> {
    let mut rows: Vec<&Status> = statuses
        .iter()
        .filter(|s| s.source_kind == source && s.matches(query))
        .collect();
    rows.sort_by_key(|s| (s.label.to_lowercase(), s.name.clone()));
    rows
}

/// Lowercase letters and digits, in words joined by single hyphens.
fn name_valid(name: &str) -> bool {
    name.len() <= NAME_MAX
        && name.split('-').all(|word| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// What the New suggestion dialog holds.
#[derive(Default)]
pub struct Form {
    pub name: String,
    pub label: String,
    pub description: String,
    pub prompt: String,
}

impl Form {
    /// The `promptSuggestion.create` params; `None` while the form is not
    /// complete.
    pub fn params(&self, layer: Layer, project_id: Option<&str>) -> Option<Value> {
        let length = |text: &str| text.trim().encode_utf16().count();
        let complete = name_valid(&self.name)
            && (1..=LABEL_MAX).contains(&length(&self.label))
            && length(&self.description) <= DESCRIPTION_MAX
            && (1..=PROMPT_MAX).contains(&length(&self.prompt));
        if !complete {
            return None;
        }
        let mut params = json!({
            "scope": "user",
            "name": self.name,
            "label": self.label.trim(),
            "prompt": self.prompt.trim(),
        });
        if layer == Layer::Project {
            params["scope"] = "project".into();
            params["projectId"] = project_id?.into();
        }
        if !self.description.trim().is_empty() {
            params["description"] = self.description.trim().into();
        }
        Some(params)
    }
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
