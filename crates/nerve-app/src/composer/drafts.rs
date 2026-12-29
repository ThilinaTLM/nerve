//! Unsent composer text per target, kept in [`LocalStorage`] like the web
//! app's `conversation-draft-store.ts`: restored when the user comes back to
//! a conversation or a new-conversation draft, dropped once sent. A draft's
//! text outlives its tab, so closing one by accident loses nothing.

use std::collections::HashMap;

use gpui::App;
use serde::{Deserialize, Serialize};

use super::state::Target;
use crate::local_storage::{ChangedElsewhere, LocalStorage};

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
    /// The project of a new-conversation draft's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
}

pub type Drafts = HashMap<String, Draft>;

fn key(target: &Target) -> String {
    match target {
        Target::Conversation(id) => format!("conversation:{id}"),
        Target::Draft { id, .. } => format!("draft:{id}"),
    }
}

fn project(target: &Target) -> Option<String> {
    match target {
        Target::Draft { project_id, .. } => Some(project_id.clone()),
        Target::Conversation(_) => None,
    }
}

/// Stores `text` for `key` (empty text removes it) and keeps the newest
/// [`MAX_DRAFTS`].
pub fn put(drafts: &mut Drafts, key: String, project_id: Option<String>, text: &str, now: i64) {
    if text.trim().is_empty() {
        drafts.remove(&key);
        return;
    }
    drafts.insert(
        key,
        Draft {
            text: text.to_string(),
            updated_at: now,
            project_id,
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
        project(target),
        text,
        chrono::Utc::now().timestamp_millis(),
    );
    LocalStorage::set(cx, STORAGE_KEY, &drafts);
}

/// Adds `text` to the end of the draft of `target`.
pub fn append(target: &Target, text: &str, cx: &mut App) {
    let mut draft = load(target, cx).unwrap_or_default();
    if !draft.is_empty() && !draft.ends_with(char::is_whitespace) {
        draft.push(' ');
    }
    draft.push_str(text);
    save(target, &draft, cx);
}

/// Whether another browser tab just changed the draft of `target`.
pub fn changed_elsewhere(target: &Target, cx: &App) -> bool {
    cx.try_global::<ChangedElsewhere>()
        .is_some_and(|c| c.key == STORAGE_KEY && c.entries.contains(&key(target)))
}

/// Moves `from`'s text to `to` (a draft that became a conversation).
pub fn rename(from: &Target, to: &Target, cx: &mut App) {
    let mut drafts: Drafts = LocalStorage::get(cx, STORAGE_KEY).unwrap_or_default();
    let Some(mut draft) = drafts.remove(&key(from)) else {
        return;
    };
    draft.project_id = project(to);
    drafts.insert(key(to), draft);
    LocalStorage::set(cx, STORAGE_KEY, &drafts);
}

/// The id of the newest draft of `project_id` with text whose tab is not
/// open (the web's `restorablePendingPrompt`).
pub fn restorable(
    drafts: &Drafts,
    project_id: &str,
    is_open: impl Fn(&str) -> bool,
) -> Option<String> {
    drafts
        .iter()
        .filter(|(_, d)| d.project_id.as_deref() == Some(project_id))
        .filter_map(|(k, d)| Some((k.strip_prefix("draft:")?, d)))
        .filter(|(id, _)| !is_open(id))
        .max_by_key(|(_, d)| d.updated_at)
        .map(|(id, _)| id.to_string())
}

/// All saved texts.
pub fn all(cx: &App) -> Drafts {
    LocalStorage::get(cx, STORAGE_KEY).unwrap_or_default()
}

#[cfg(test)]
#[path = "tests/drafts.rs"]
mod tests;
