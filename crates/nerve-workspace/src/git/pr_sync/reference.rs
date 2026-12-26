//! Pull requests a conversation created, matched against repository remotes.

use nerve_contracts::{ConversationReference, ConversationReferenceRelationship};
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatedPr {
    pub host: String,
    pub owner: String,
    pub repo: String,
    pub number: i64,
}

impl CreatedPr {
    /// Whether this is a pull request of the remote with [`PrSource::remote_key`] `key`.
    ///
    /// [`PrSource::remote_key`]: super::PrSource::remote_key
    pub fn matches(&self, key: &str) -> bool {
        key == format!("{}/{}/{}", self.host, self.owner, self.repo).to_lowercase()
    }
}

pub fn created_pr_reference(reference: &ConversationReference) -> Option<CreatedPr> {
    if reference.relationship != ConversationReferenceRelationship::Created {
        return None;
    }
    let url = Url::parse(reference.url.as_deref()?).ok()?;
    let host = url.host_str().filter(|host| *host == "github.com")?;
    let path = url.path().strip_prefix('/')?;
    let path = path.strip_suffix('/').unwrap_or(path);
    let parts: Vec<&str> = path.split('/').collect();
    let [owner, repo, "pull", number] = parts.as_slice() else {
        return None;
    };
    if owner.is_empty() || repo.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(CreatedPr {
        host: host.to_string(),
        owner: (*owner).to_string(),
        repo: (*repo).to_string(),
        number: number.parse().ok()?,
    })
}

#[cfg(test)]
#[path = "tests/reference.rs"]
mod tests;
