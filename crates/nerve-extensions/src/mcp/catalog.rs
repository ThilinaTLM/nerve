//! The entries of the user's and a project's `mcp.json` with their review state, and why
//! an entry may not start.

use super::config::{self, Audience, ConfigFile, Entry, Scope, digest};
use nerve_contracts::TrustState;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

/// The user's recorded decisions, from memory.
pub trait TrustStore: Send + Sync {
    /// The review of a resource as it is now. `project_id` is absent for the user's own.
    fn state(
        &self,
        kind: &str,
        project_id: Option<&str>,
        resource_key: &str,
        content_digest: &str,
    ) -> TrustState;
}

/// Where the user decides about an entry.
pub fn settings_page(scope: Scope) -> &'static str {
    match scope {
        Scope::User => "Settings → MCP servers, User column",
        Scope::Project => "Settings → MCP servers, project column",
    }
}

#[derive(Clone, Debug)]
pub struct CatalogEntry {
    pub scope: Scope,
    /// Of a project's entry.
    pub project_id: Option<String>,
    pub server: Entry,
    pub digest: String,
    pub review: TrustState,
}

#[derive(Clone, Debug)]
pub struct Project {
    pub id: String,
    pub directory: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct CatalogView {
    pub user: ConfigFile,
    pub project: Option<ConfigFile>,
    /// What a name means now: the user's entry, or a trusted project entry.
    pub active: Vec<CatalogEntry>,
    /// Project entries waiting behind a user entry of the same name.
    pub waiting: Vec<CatalogEntry>,
    /// User entries a trusted project entry replaces.
    pub shadowed: Vec<CatalogEntry>,
}

#[derive(Clone)]
pub struct Catalog {
    /// The Nerve home.
    pub home: PathBuf,
    pub trust: Arc<dyn TrustStore>,
}

impl Catalog {
    pub fn entry(&self, scope: Scope, project_id: Option<&str>, server: &Entry) -> CatalogEntry {
        let project_id = project_id.filter(|_| scope == Scope::Project);
        let digest = digest(scope, server);
        let review = self
            .trust
            .state("mcp_server", project_id, &server.name, &digest);
        CatalogEntry {
            scope,
            project_id: project_id.map(str::to_string),
            server: server.clone(),
            digest,
            review,
        }
    }

    pub async fn load(&self, project: Option<&Project>) -> CatalogView {
        let user = config::read(&config::user_path(&self.home)).await;
        let file = match project {
            Some(project) => Some(config::read(&config::project_path(&project.directory)).await),
            None => None,
        };
        let mut view = CatalogView::default();
        for server in &user.servers {
            view.active.push(self.entry(Scope::User, None, server));
        }
        let project_id = project.map(|p| p.id.as_str());
        for server in file.iter().flat_map(|f| &f.servers) {
            let entry = self.entry(Scope::Project, project_id, server);
            match view
                .active
                .iter_mut()
                .find(|own| own.server.name == server.name)
            {
                None => view.active.push(entry),
                Some(own) if entry.review == TrustState::Trusted => {
                    view.shadowed.push(std::mem::replace(own, entry));
                }
                Some(_) => view.waiting.push(entry),
            }
        }
        view.user = user;
        view.project = file;
        view
    }
}

/// The MCP switches of a conversation's settings.
#[derive(Clone, Debug, Default)]
pub struct Enablement {
    pub servers: BTreeMap<String, bool>,
    pub defaults: Option<bool>,
    /// The layer that decided each server.
    pub sources: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Disabled,
    NeedsReview,
    Declined,
}

impl Enablement {
    fn decided(&self, name: &str) -> Option<bool> {
        self.servers.get(name).copied().or(self.defaults)
    }
}

/// Why an entry may not start.
pub fn block(entry: &CatalogEntry, enablement: &Enablement) -> Option<Block> {
    let own = entry.server.config.get("enabled") != Some(&false.into());
    if !enablement.decided(&entry.server.name).unwrap_or(own) {
        return Some(Block::Disabled);
    }
    match entry.review {
        TrustState::Trusted => None,
        TrustState::NeedsReview => Some(Block::NeedsReview),
        TrustState::Declined => Some(Block::Declined),
    }
}

fn turned_off_by(entry: &CatalogEntry, enablement: &Enablement) -> &'static str {
    let name = &entry.server.name;
    if enablement.decided(name).is_none() {
        return r#""enabled": false in the entry"#;
    }
    match enablement.sources.get(name).map(String::as_str) {
        Some("requirement" | "recommendation") => "the agent profile",
        Some("conversation") => "this conversation's MCP switch",
        Some("launch") => "the sub-agent's launch settings",
        Some("process") => "the process settings",
        Some("project") => "the project's agent settings",
        Some("user") => "the user's agent settings",
        Some("builtin") => "Nerve's built-in default",
        Some("frozen") => "the settings frozen when this sub-agent was created",
        _ => {
            "an MCP switch of the conversation, the agent profile, the project's agent settings or the user's agent settings"
        }
    }
}

pub fn block_message(
    entry: &CatalogEntry,
    block: Block,
    enablement: &Enablement,
    audience: Audience,
) -> String {
    let page = settings_page(entry.scope);
    let off_by = || turned_off_by(entry, enablement);
    match (audience, block) {
        (Audience::User, Block::Disabled) => {
            format!("Turned off by {}. Turn it on to use it.", off_by())
        }
        (Audience::User, Block::NeedsReview) => {
            "Waiting for your approval. Review it to use it.".to_string()
        }
        (Audience::User, Block::Declined) => {
            "You declined this entry. Approve it to use it.".to_string()
        }
        (Audience::Agent, Block::Disabled) => {
            format!(
                "Turned off by {}. The user turns it on in {page}.",
                off_by()
            )
        }
        (Audience::Agent, Block::NeedsReview) => {
            format!("Waiting for the user's approval. The user reviews it in {page}.")
        }
        (Audience::Agent, Block::Declined) => format!(
            "The user declined this entry. It stays off until the user approves it in {page}."
        ),
    }
}

#[cfg(test)]
#[path = "tests/catalog.rs"]
mod tests;
