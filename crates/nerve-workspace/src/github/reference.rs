//! Pull requests and issues a conversation created, matched against repository remotes.

use nerve_contracts::{ConversationReference, ConversationReferenceRelationship};
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreatedKind {
    PullRequest,
    Issue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Created {
    pub kind: CreatedKind,
    pub host: String,
    pub owner: String,
    pub repo: String,
    pub number: i64,
}

impl Created {
    /// Whether this belongs to the remote with [`PrSource::remote_key`] `key`.
    ///
    /// [`PrSource::remote_key`]: crate::git::pr_sync::PrSource::remote_key
    pub fn matches(&self, key: &str) -> bool {
        key == format!("{}/{}/{}", self.host, self.owner, self.repo).to_lowercase()
    }
}

pub fn created_reference(reference: &ConversationReference) -> Option<Created> {
    if reference.relationship != ConversationReferenceRelationship::Created {
        return None;
    }
    let url = Url::parse(reference.url.as_deref()?).ok()?;
    let host = url.host_str().filter(|host| *host == "github.com")?;
    let path = url.path().strip_prefix('/')?;
    let path = path.strip_suffix('/').unwrap_or(path);
    let parts: Vec<&str> = path.split('/').collect();
    let [owner, repo, kind, number] = parts.as_slice() else {
        return None;
    };
    let kind = match *kind {
        "pull" => CreatedKind::PullRequest,
        "issues" => CreatedKind::Issue,
        _ => return None,
    };
    if owner.is_empty() || repo.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(Created {
        kind,
        host: host.to_string(),
        owner: (*owner).to_string(),
        repo: (*repo).to_string(),
        number: number.parse().ok()?,
    })
}

#[cfg(test)]
#[path = "tests/reference.rs"]
mod tests;
