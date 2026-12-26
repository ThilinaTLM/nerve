//! The profile files the two pages list (the web's `profile-groups.ts` and
//! `profile-kind.ts`).

use serde::Deserialize;
use serde_json::Value;

/// An entry of `agentProfiles.list` and `agentProfiles.read`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub source: String,
    pub trust_state: Option<String>,
    /// `builtin` or `user`: the lower level this copy hides.
    pub shadows: Option<String>,
    /// The file, for user and project profiles.
    pub path: String,
    pub digest: String,
    /// There is a file of this level to delete.
    pub local: bool,
    pub definition: Option<Value>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Diagnostic {
    pub code: String,
    pub path: String,
    pub pointer: String,
}

/// The two settings pages over the same files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Lead,
    Subagent,
}

impl Kind {
    /// The stored `usableBy`.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Lead => "lead",
            Kind::Subagent => "subagent",
        }
    }
}

/// Declaration order is the list's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Project,
    User,
    Builtin,
}

impl Origin {
    pub fn key(self) -> &'static str {
        match self {
            Origin::Project => "project",
            Origin::User => "user",
            Origin::Builtin => "builtin",
        }
    }
}

/// One profile as defined in one origin.
#[derive(Clone, Debug)]
pub struct Row {
    pub origin: Origin,
    pub entry: Entry,
    /// A project copy hides this profile in the open project.
    pub replaced: bool,
}

pub fn row_id(origin: Origin, name: &str) -> String {
    format!("{}:{name}", origin.key())
}

impl Row {
    /// `origin:name`, the item of its page.
    pub fn id(&self) -> String {
        row_id(self.origin, &self.entry.name)
    }

    pub fn definition(&self) -> Option<&Value> {
        self.entry.definition.as_ref()
    }

    pub fn label(&self) -> &str {
        self.definition()
            .and_then(|d| d["label"].as_str())
            .unwrap_or(&self.entry.name)
    }

    fn trust(&self) -> Option<&str> {
        self.entry
            .trust_state
            .as_deref()
            .filter(|_| self.origin != Origin::Builtin)
    }

    pub fn waiting(&self) -> bool {
        self.trust() == Some("needs_review")
    }

    pub fn declined(&self) -> bool {
        self.trust() == Some("declined")
    }

    pub fn untrusted(&self) -> bool {
        self.trust().is_some_and(|t| t != "trusted")
    }

    pub fn problem(&self) -> Option<&'static str> {
        if self.definition().is_none() {
            return Some("This file can't be read");
        }
        self.waiting().then_some("Waiting for your review")
    }

    /// The profile can be launched, so it has launch switches.
    pub fn launchable(&self) -> bool {
        self.definition().is_some_and(|d| d["usableBy"] != "lead")
    }

    /// Whether its file starts it on: the default below both layers.
    pub fn enabled_by_default(&self) -> bool {
        self.definition()
            .and_then(|d| d["enabled"].as_bool())
            .unwrap_or(true)
    }
}

/// The user listing (user and built-in profiles) and the project's, by origin.
/// Only the profiles of `kind` (all without one); files that cannot be read
/// are listed on both pages.
pub fn rows(user: &[Entry], project: Option<&[Entry]>, kind: Option<Kind>) -> Vec<Row> {
    let project: Vec<&Entry> = project
        .into_iter()
        .flatten()
        .filter(|e| e.source == "project")
        .collect();
    let belongs = |entry: &Entry| match (kind, &entry.definition) {
        (Some(kind), Some(d)) => d["usableBy"] == kind.key() || d["usableBy"] == "both",
        _ => true,
    };
    let row = |origin: Origin, entry: &Entry| Row {
        origin,
        entry: entry.clone(),
        replaced: origin != Origin::Project && project.iter().any(|p| p.name == entry.name),
    };
    let of = |origin: Origin| {
        user.iter()
            .filter(move |e| e.source == origin.key() && belongs(e))
            .map(move |e| row(origin, e))
    };
    project
        .iter()
        .filter(|e| belongs(e))
        .map(|e| row(Origin::Project, e))
        .chain(of(Origin::User))
        .chain(of(Origin::Builtin))
        .collect()
}

#[cfg(test)]
#[path = "tests/catalog.rs"]
mod tests;
