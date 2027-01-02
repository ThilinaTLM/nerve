//! The Skills page's rules (the web's `skill-catalog.ts`, `skill-review.ts`
//! and the row logic of `SkillsSettingsPage.svelte`): what each skill is at
//! each layer, what a layer's file stores, and the entries no skill uses.

use nerve_client::contracts::TrustState;
use nerve_ui::components::names_group;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::composer::settings::{escape, skill_group_names, skill_kind};
use crate::settings::layered::{Layer, Layered};

/// Search appears on lists at least this long (`SETTINGS_SEARCH_MIN`).
pub const SEARCH_MIN: usize = 20;

/// The buckets of skill overrides (`skillOverrideKinds`).
pub const KINDS: [&str; 4] = ["file", "nerve", "agentBrowser", "browserValet"];

/// Declaration order is the list's order: Project, User, Nerve's own, then
/// the browser CLIs.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Project,
    User,
    Nerve,
    AgentBrowser,
    BrowserValet,
}

impl Source {
    pub const ALL: [Source; 5] = [
        Source::Project,
        Source::User,
        Source::Nerve,
        Source::AgentBrowser,
        Source::BrowserValet,
    ];

    pub fn kind(self) -> &'static str {
        match self {
            Source::Project | Source::User => skill_kind("file"),
            Source::AgentBrowser => "agentBrowser",
            Source::BrowserValet => "browserValet",
            Source::Nerve => "nerve",
        }
    }

    fn group_names(self) -> &'static [&'static str] {
        skill_group_names(match self {
            Source::Project => "project",
            Source::User => "user",
            _ => self.kind(),
        })
    }
}

/// An entry of `skill.list`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub file_path: String,
    pub source: Source,
    /// Absent where no decision is needed.
    pub trust_state: Option<TrustState>,
    #[serde(default)]
    pub changed_since_decision: bool,
}

impl Skill {
    /// The agent is not told about it until the user trusts it.
    pub fn pending(&self) -> bool {
        self.trust_state
            .is_some_and(|state| state != TrustState::Trusted)
    }

    /// The row's problem line while it waits; a decline has none.
    pub fn approval_problem(&self) -> Option<&'static str> {
        let text = if self.changed_since_decision {
            "Changed since you trusted it"
        } else {
            "Waiting for your review"
        };
        (self.trust_state == Some(TrustState::NeedsReview)).then_some(text)
    }

    /// A user or project skill with a decision has its own page.
    pub fn reviewable(&self) -> bool {
        self.source == Source::Project
            || (self.source == Source::User && self.trust_state.is_some())
    }

    pub fn item(&self) -> String {
        let scope = if self.source == Source::Project {
            "project"
        } else {
            "user"
        };
        format!("{scope}:{}", self.name)
    }

    /// The query names the skill's group, or every word of it is in the name
    /// or the description.
    pub fn matches(&self, query: &str) -> bool {
        if names_group(self.source.group_names(), query) {
            return true;
        }
        let text = format!("{} {}", self.name, self.description).to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|term| text.contains(term))
    }
}

/// The scope and name of an item (`user:<name>` or `project:<name>`).
pub fn parse_item(item: &str) -> Option<(Layer, &str)> {
    match item.split_once(':')? {
        ("user", name) => Some((Layer::User, name)),
        ("project", name) => Some((Layer::Project, name)),
        _ => None,
    }
}

/// The pointer of a layer's choice, for resets.
pub fn pointer(kind: &str, name: &str) -> String {
    format!("/overrides/skills/{kind}/{}", escape(name))
}

fn named<'a>(document: &'a Value, kind: &str) -> Option<&'a Map<String, Value>> {
    document["skills"][kind].as_object()
}

fn named_value(document: &Value, kind: &str, name: &str) -> Option<bool> {
    named(document, kind)?.get(name)?.as_bool()
}

fn default_value(document: &Value, kind: &str) -> Option<bool> {
    document["skills"]["defaults"][kind].as_bool()
}

/// A document's decision for a skill: its named entry, else its source
/// default. Named entries and defaults compete within a layer.
pub fn decision(document: &Value, kind: &str, name: &str) -> Option<bool> {
    named_value(document, kind, name).or_else(|| default_value(document, kind))
}

/// The choice a layer's file makes of its own (`settingsOverrideView`): an
/// entry that only repeats what is inherited counts as none.
pub fn stored(overrides: &Value, inherited: &Value, kind: &str, name: &str) -> Option<bool> {
    let value = named_value(overrides, kind, name)?;
    let local = default_value(overrides, kind);
    let lower = default_value(inherited, kind);
    // Even an equal source default can mask lower-layer named exceptions.
    let keep_default = local.is_some()
        && (local != lower
            || named(inherited, kind).is_some_and(|entries| {
                entries.iter().any(|(name, value)| {
                    named_value(overrides, kind, name).is_none() && value.as_bool() != local
                })
            }));
    let baseline = if keep_default {
        local
    } else {
        named_value(inherited, kind, name).or(lower)
    };
    (Some(value) != baseline).then_some(value)
}

/// A layer's document: what its file says and what is below it.
#[derive(Clone, Copy)]
pub struct Sides<'a> {
    pub overrides: &'a Value,
    pub inherited: &'a Value,
}

#[derive(Debug)]
pub struct Row<'a> {
    pub skill: &'a Skill,
    pub value: Layered<bool>,
    /// What applies at User level.
    pub user: bool,
    /// What applies in the project.
    pub project: bool,
    /// The project sets it itself.
    pub project_set: bool,
    /// A project skill of this name replaces this one in the project.
    pub replaced: bool,
}

/// The rows of the list. `project` is `None` without a project column; a
/// locked one is never read, so it is never written either.
pub fn rows<'a>(
    skills: &'a [Skill],
    user: Sides,
    project: Option<Sides>,
    layered: bool,
) -> Vec<Row<'a>> {
    skills
        .iter()
        .filter(|skill| layered || skill.source != Source::Project)
        .map(|skill| {
            let (kind, name) = (skill.source.kind(), skill.name.as_str());
            let builtin = decision(user.inherited, kind, name).unwrap_or(false);
            let at_user = decision(user.overrides, kind, name).unwrap_or(builtin);
            let at_project = project
                .and_then(|p| decision(p.overrides, kind, name))
                .unwrap_or(at_user);
            let project_stored = project.and_then(|p| stored(p.overrides, p.inherited, kind, name));
            // A project skill has no User layer: it inherits its default.
            let owned = skill.source == Source::Project;
            Row {
                skill,
                value: Layered {
                    builtin_default: if owned { at_user } else { builtin },
                    user: (!owned)
                        .then(|| stored(user.overrides, user.inherited, kind, name))
                        .flatten(),
                    project: project_stored,
                },
                user: at_user,
                project: at_project,
                project_set: project_stored.is_some(),
                replaced: layered
                    && skill.source == Source::User
                    && skills
                        .iter()
                        .any(|s| s.source == Source::Project && s.name == skill.name),
            }
        })
        .collect()
}

/// A saved decision for a skill name that is not installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Orphan {
    pub layer: Layer,
    pub kind: &'static str,
    pub name: String,
    pub enabled: bool,
}

pub fn orphans(rows: &[Row], layers: &[(Layer, Sides)]) -> Vec<Orphan> {
    let mut result = Vec::new();
    for &(layer, sides) in layers {
        for kind in KINDS {
            for name in named(sides.overrides, kind).into_iter().flat_map(Map::keys) {
                if rows
                    .iter()
                    .any(|r| r.skill.source.kind() == kind && r.skill.name == *name)
                {
                    continue;
                }
                if let Some(enabled) = stored(sides.overrides, sides.inherited, kind, name) {
                    result.push(Orphan {
                        layer,
                        kind,
                        name: name.clone(),
                        enabled,
                    });
                }
            }
        }
    }
    result
}

#[cfg(test)]
#[path = "tests/catalog.rs"]
mod tests;
