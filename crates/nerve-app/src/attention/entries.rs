//! What is broken or waits for the user, from the resource registry (the web's
//! `configuration-attention.ts`).

use std::collections::{BTreeMap, HashSet};

use nerve_client::contracts::{
    ConfigurationResource, ConfigurationResourceDiagnosticsItemLevel as Level,
    ConfigurationResourceKind as Kind, ConfigurationResourceScope as ResourceScope,
    ConfigurationResourceState as State, ConfigurationReviewTarget,
    ConfigurationReviewTargetKind as TargetKind, ConfigurationReviewTargetScope as TargetScope,
};

/// The two groups of the bell: items that wait for the user, and items that
/// do not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Review,
    Broken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    User,
    Project,
}

impl Scope {
    pub fn key(self) -> &'static str {
        match self {
            Scope::User => "user",
            Scope::Project => "project",
        }
    }

    /// "User" / "Project", the only names the layers have.
    pub fn label(self) -> &'static str {
        match self {
            Scope::User => "User",
            Scope::Project => "Project",
        }
    }
}

/// A settings page in one of the two scopes; `item` opens a detail page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub scope: Scope,
    pub page: &'static str,
    pub item: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskAgent {
    Fix,
    Upgrade,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Stable across refreshes: list keys and the island use it.
    pub key: String,
    pub group: Group,
    pub kind: Kind,
    pub id: String,
    pub scope: Scope,
    pub path: Option<String>,
    pub title: String,
    /// Where it comes from, in the user's terms.
    pub origin: &'static str,
    /// The first diagnostic's own words, or what waits for the user.
    pub detail: String,
    /// Where "Review" (waiting) or "Details" (not working) lands.
    pub target: Option<Target>,
    /// The agent can repair it; it never approves anything.
    pub ask_agent: Option<AskAgent>,
    /// `(level, code, message, pointer)`: what the agent works from.
    pub diagnostics: Vec<(&'static str, String, String, Option<String>)>,
}

impl Entry {
    /// The review dialog's target; project items name `project_id`.
    pub fn review_target(&self, project_id: Option<&str>) -> ConfigurationReviewTarget {
        ConfigurationReviewTarget {
            id: self.id.clone(),
            kind: target_kind(self.kind),
            project_id: (self.scope == Scope::Project)
                .then(|| project_id.map(str::to_string))
                .flatten(),
            scope: match self.scope {
                Scope::User => TargetScope::User,
                Scope::Project => TargetScope::Project,
            },
        }
    }
}

pub const PROJECT_ORIGIN: &str = "In this project, from the repository";
pub const USER_ORIGIN: &str = "Yours, every project";

fn target_kind(kind: Kind) -> TargetKind {
    match kind {
        Kind::AgentPreferences => TargetKind::AgentPreferences,
        Kind::AgentProfile => TargetKind::AgentProfile,
        Kind::RuleSet => TargetKind::RuleSet,
        Kind::PermissionOverlay => TargetKind::PermissionOverlay,
        Kind::LaunchCatalog => TargetKind::LaunchCatalog,
        Kind::McpServers => TargetKind::McpServers,
        Kind::Skill => TargetKind::Skill,
        Kind::PromptSuggestion => TargetKind::PromptSuggestion,
        Kind::Extension => TargetKind::Extension,
    }
}

pub fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::AgentPreferences => "Agent settings",
        Kind::AgentProfile => "Agent profile",
        Kind::RuleSet => "Permission rule set",
        Kind::PermissionOverlay => "Permission rules",
        Kind::LaunchCatalog => "Launch definitions",
        Kind::McpServers => "MCP servers",
        Kind::Skill => "Skill",
        Kind::PromptSuggestion => "Suggestion",
        Kind::Extension => "Extension",
    }
}

/// The name of the kind in the daemon's data (`agent-profile`).
fn kind_key(kind: Kind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn subject(resource: &ConfigurationResource) -> String {
    let label = kind_label(resource.kind);
    match resource.kind {
        // The `mcp.json` file itself, or one server in it.
        Kind::McpServers if resource.id == "mcp.json" => label.to_string(),
        Kind::McpServers => format!("MCP server {}", resource.id),
        // Kinds whose id is the name of a file, so the label says what it is.
        Kind::AgentPreferences | Kind::PermissionOverlay | Kind::LaunchCatalog => label.to_string(),
        _ => format!("{label} {}", resource.id),
    }
}

fn scope_of(resource: &ConfigurationResource) -> Option<Scope> {
    match resource.scope {
        ResourceScope::User => Some(Scope::User),
        ResourceScope::Project => Some(Scope::Project),
        _ => None,
    }
}

/// Waiting for the user, or not working. Warnings never qualify.
fn group_of(resource: &ConfigurationResource) -> Option<Group> {
    scope_of(resource)?;
    if resource.state == State::NeedsReview {
        return Some(Group::Review);
    }
    let broken = matches!(resource.state, State::Invalid | State::Incompatible)
        || resource.diagnostics.iter().any(|d| d.level == Level::Error);
    broken.then_some(Group::Broken)
}

/// Which of the two profile pages lists a profile; `None` means Agents.
pub type ProfilePageOf<'a> = &'a dyn Fn(Scope, &str) -> Option<&'static str>;

/// The settings page where the item is decided or fixed, in its scope.
fn target_of(
    resource: &ConfigurationResource,
    scope: Scope,
    group: Group,
    profile_page: ProfilePageOf,
) -> Option<Target> {
    let id = &resource.id;
    let item = |page, item: Option<String>| Some(Target { scope, page, item });
    let waiting = group == Group::Review;
    let scoped = || Some(format!("{}:{id}", scope.key()));
    match resource.kind {
        // Only a skill that waits has a review page; a broken one is not listed.
        Kind::Skill => item("skills", waiting.then(scoped).flatten()),
        Kind::Extension => item("extensions", Some(id.clone())),
        Kind::PromptSuggestion => item("suggestions", None),
        // Launches are edited in the Launches panel; the entry offers the file.
        Kind::LaunchCatalog => None,
        Kind::McpServers => item(
            "mcp-servers",
            (waiting && id != "mcp.json").then(scoped).flatten(),
        ),
        Kind::AgentProfile => item(
            profile_page(scope, id).unwrap_or("agents"),
            waiting.then(scoped).flatten(),
        ),
        Kind::RuleSet | Kind::PermissionOverlay => item("permission-rules", None),
        Kind::AgentPreferences => item("general", None),
    }
}

fn review_detail(resource: &ConfigurationResource) -> &'static str {
    match resource.kind {
        Kind::Skill
            if resource
                .diagnostics
                .iter()
                .any(|d| d.code == "approval-outdated") =>
        {
            "Changed since you trusted it. Not used until you trust it again."
        }
        Kind::Skill => "Not used until you trust it.",
        Kind::Extension => "Not loaded until you allow it.",
        Kind::McpServers => "Not started until you trust it.",
        _ => "Ignored until you trust it.",
    }
}

/// The entry for a resource, or `None` when it needs nobody.
pub fn entry(resource: &ConfigurationResource, profile_page: ProfilePageOf) -> Option<Entry> {
    let group = group_of(resource)?;
    let scope = scope_of(resource)?;
    let label = subject(resource);
    let upgrade = resource.kind == Kind::Extension && resource.state == State::Incompatible;
    Some(Entry {
        key: [
            kind_key(resource.kind).as_str(),
            scope.key(),
            resource.id.as_str(),
            resource.path.as_deref().unwrap_or(""),
        ]
        .join("\u{0}"),
        group,
        kind: resource.kind,
        id: resource.id.clone(),
        scope,
        path: resource.path.clone().filter(|p| !p.is_empty()),
        title: match group {
            Group::Review => label,
            Group::Broken if upgrade => format!("{label} needs an upgrade"),
            Group::Broken => format!("{label} can't load"),
        },
        origin: match scope {
            Scope::Project => PROJECT_ORIGIN,
            Scope::User => USER_ORIGIN,
        },
        // The diagnostic of a waiting item addresses the agent; the user
        // reads this line.
        detail: match group {
            Group::Review => review_detail(resource).to_string(),
            Group::Broken => resource
                .diagnostics
                .first()
                .map(|d| d.message.clone())
                .unwrap_or_default(),
        },
        target: target_of(resource, scope, group, profile_page),
        ask_agent: (group == Group::Broken).then_some(if upgrade {
            AskAgent::Upgrade
        } else {
            AskAgent::Fix
        }),
        diagnostics: resource
            .diagnostics
            .iter()
            .map(|d| {
                (
                    if d.level == Level::Error {
                        "error"
                    } else {
                        "warning"
                    },
                    d.code.clone(),
                    d.message.clone(),
                    d.pointer.clone(),
                )
            })
            .collect(),
    })
}

fn normalize_path(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
}

/// Entries for the registry's resources. A file another health entry already
/// shows (`already_shown`) is left to it.
pub fn entries(
    resources: &[ConfigurationResource],
    already_shown: &[String],
    profile_page: ProfilePageOf,
) -> Vec<Entry> {
    let shown: HashSet<&str> = already_shown.iter().map(|p| normalize_path(p)).collect();
    let mut seen = HashSet::new();
    resources
        .iter()
        .filter_map(|r| entry(r, profile_page))
        .filter(|e| !seen.contains(&e.key) && seen.insert(e.key.clone()))
        .filter(|e| {
            !(e.group == Group::Broken
                && e.path
                    .as_deref()
                    .is_some_and(|p| shown.contains(normalize_path(p))))
        })
        .collect()
}

/// Project items that wait for a decision and have a page to decide them on.
pub fn project_review(entries: &[Entry]) -> impl Iterator<Item = &Entry> {
    entries
        .iter()
        .filter(|e| e.group == Group::Review && e.scope == Scope::Project && e.target.is_some())
}

/// The welcome's one-line reminder of a project's undecided items.
pub fn review_reminder(count: usize) -> String {
    if count == 1 {
        "1 project file needs your review".into()
    } else {
        format!("{count} project files need your review")
    }
}

/// Items waiting for review: per scope, and per settings page. Broken items
/// count nowhere.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub project: usize,
    pub user: usize,
    pub project_pages: BTreeMap<&'static str, usize>,
    pub user_pages: BTreeMap<&'static str, usize>,
}

impl Counts {
    /// The nav badge of a page: User and project together.
    pub fn page(&self, page: &str) -> usize {
        self.user_pages.get(page).copied().unwrap_or(0)
            + self.project_pages.get(page).copied().unwrap_or(0)
    }
}

pub fn counts(entries: &[Entry]) -> Counts {
    let mut counts = Counts::default();
    for entry in entries.iter().filter(|e| e.group == Group::Review) {
        match entry.scope {
            Scope::Project => counts.project += 1,
            Scope::User => counts.user += 1,
        }
        if let Some(target) = &entry.target {
            let pages = match target.scope {
                Scope::Project => &mut counts.project_pages,
                Scope::User => &mut counts.user_pages,
            };
            *pages.entry(target.page).or_insert(0) += 1;
        }
    }
    counts
}

/// The prompt that starts the Forge conversation; it names the item and
/// grants nothing.
pub fn ask_agent_prompt(entry: &Entry) -> String {
    let mut lines = vec![
        if entry.ask_agent == Some(AskAgent::Upgrade) {
            "Upgrade this configuration so it works with the current version of Nerve."
        } else {
            "Fix this configuration so it loads."
        }
        .to_string(),
        String::new(),
        format!(
            "Kind: {} ({})",
            kind_label(entry.kind),
            kind_key(entry.kind)
        ),
        format!("Id: {}", entry.id),
        format!(
            "Scope: {}",
            match entry.scope {
                Scope::Project => "project (from the repository)",
                Scope::User => "user (every project)",
            }
        ),
    ];
    lines.extend(entry.path.as_ref().map(|path| format!("Path: {path}")));
    lines.push("Problems:".into());
    lines.extend(
        entry
            .diagnostics
            .iter()
            .map(|(level, code, message, pointer)| {
                let at = pointer
                    .as_deref()
                    .filter(|p| !p.is_empty())
                    .map(|p| format!(" ({p})"))
                    .unwrap_or_default();
                format!("- [{level}] {code}: {message}{at}")
            }),
    );
    lines.push(String::new());
    lines.push("Do not approve or trust anything; I review that myself.".into());
    lines.join("\n")
}

#[cfg(test)]
#[path = "tests/entries.rs"]
mod tests;
