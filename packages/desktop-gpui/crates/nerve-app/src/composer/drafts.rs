//! Unsent composer text per target, kept in [`LocalStorage`] like the web
//! app's `conversation-draft-store.ts`: restored when the user comes back to
//! a conversation or a project's new-conversation draft, dropped once sent.

use std::collections::HashMap;

use gpui::App;
use serde::{Deserialize, Serialize};

use super::state::Target;
use crate::local_storage::LocalStorage;

/// The drafts' key in [`LocalStorage`].
const STORAGE_KEY: &str = "composer.drafts";
/// The most drafts kept; the least recently edited go first.
const MAX_DRAFTS: usize = 50;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub text: String,
    /// Milliseconds since the epoch.
    pub updated_at: i64,
}

pub type Drafts = HashMap<String, Draft>;

fn key(target: &Target) -> String {
    match target {
        Target::Conversation(id) => format!("conversation:{id}"),
        Target::Draft(project) => format!("project:{project}"),
    }
}

/// Stores `text` for `key` (empty text removes it) and keeps the newest
/// [`MAX_DRAFTS`].
pub fn put(drafts: &mut Drafts, key: String, text: &str, now: i64) {
    if text.trim().is_empty() {
        drafts.remove(&key);
        return;
    }
    drafts.insert(
        key,
        Draft {
            text: text.to_string(),
            updated_at: now,
        },
    );
    while drafts.len() > MAX_DRAFTS {
        let oldest = drafts
            .iter()
            .min_by_key(|(_, d)| d.updated_at)
            .map(|(k, _)| k.clone());
        match oldest {
            Some(k) => drafts.remove(&k),
            None => break,
        };
    }
}

/// The saved text for `target`.
pub fn load(target: &Target, cx: &App) -> Option<String> {
    LocalStorage::get::<Drafts>(cx, STORAGE_KEY)?
        .remove(&key(target))
        .map(|d| d.text)
}

/// Saves `text` as the draft of `target`; empty text forgets it.
pub fn save(target: &Target, text: &str, cx: &mut App) {
    let mut drafts: Drafts = LocalStorage::get(cx, STORAGE_KEY).unwrap_or_default();
    let had = drafts.contains_key(&key(target));
    if !had && text.trim().is_empty() {
        return;
    }
    put(
        &mut drafts,
        key(target),
        text,
        chrono::Utc::now().timestamp_millis(),
    );
    LocalStorage::set(cx, STORAGE_KEY, &drafts);
}

#[cfg(test)]
#[path = "tests/drafts.rs"]
mod tests;
