//! Unified `@` completions: one search index per project, cached source catalogs, small
//! per-conversation overlays and a ranking policy over the lexical matches.

mod agent_config;
mod context;
mod document;
mod providers;
mod ranking;
mod seeds;
mod service;
mod source_state;
mod usage;

use nerve_contracts::CompletionKind;

pub use agent_config::{AgentServiceConfiguration, CapabilityTrust};
pub use context::{CompletionContextReader, ConversationHistory, ConversationMeta};
pub use document::{
    CompletionProvider, Document, DocumentItem, ProviderScope, Snapshot, SnapshotMeta, Toggle,
    completion_document_id,
};
pub use providers::{
    ChildConversation, CompletionConfiguration, CompletionSources, FileEntry, ProfileEntry,
    RemoteRepo, RemoteSnapshot, RepoDiscovery, ScopeSettings, create_providers,
};
pub use ranking::CompletionContext;
pub use service::{Cause, CompletionDependencies, CompletionService};

/// Splits a `pr:`-like prefix from the query. Unknown prefixes stay part of the text.
pub fn parse_completion_intent(raw: &str) -> (String, Option<&'static [CompletionKind]>) {
    use CompletionKind as Kind;
    let token = nerve_compat::text::trim(raw).trim_start_matches('@');
    let Some((prefix, rest)) = token.split_once(':') else {
        return (token.to_owned(), None);
    };
    let kinds: &'static [Kind] = match nerve_compat::text::to_lower_case(prefix).as_ref() {
        "file" => &[Kind::File, Kind::Directory],
        "pr" => &[Kind::PullRequest],
        "issue" => &[Kind::Issue],
        "skill" => &[Kind::Skill],
        "tool" => &[Kind::Tool],
        "profile" => &[Kind::AgentProfile],
        "agent" => &[Kind::AgentProfile, Kind::Subagent],
        "launch" => &[Kind::Launch, Kind::LaunchDefinition],
        _ => return (token.to_owned(), None),
    };
    (rest.to_owned(), Some(kinds))
}

fn is_unsafe_query(query: &str) -> bool {
    if query.is_empty() {
        return false;
    }
    let query = query.replace('\\', "/");
    let drive = query.as_bytes();
    query.starts_with('/')
        || (drive.len() > 2 && drive[0].is_ascii_alphabetic() && &drive[1..3] == b":/")
        || std::path::Path::new(&query).is_absolute()
        || query.split('/').any(|segment| segment == "..")
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
