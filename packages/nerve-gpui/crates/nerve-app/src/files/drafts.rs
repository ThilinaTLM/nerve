//! Unsaved text of file tabs, mirrored to `LocalStorage` (`files.drafts`) so
//! a crash or kill does not lose it. A draft is offered back only when the
//! file's revision is the one it was written against.

use std::collections::BTreeMap;

use gpui::App;
use serde::{Deserialize, Serialize};

use crate::local_storage::LocalStorage;

const KEY: &str = "files.drafts";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    /// The file revision the draft was typed against.
    pub revision: String,
    pub text: String,
}

type Drafts = BTreeMap<String, Draft>;

/// The draft of the tab `id` (a `FileTab::id`).
pub fn get(cx: &App, id: &str) -> Option<Draft> {
    LocalStorage::get::<Drafts>(cx, KEY)?.remove(id)
}

/// Stores or, with `None`, removes the draft of tab `id`.
pub fn set(cx: &mut App, id: &str, draft: Option<Draft>) {
    let mut drafts = LocalStorage::get::<Drafts>(cx, KEY).unwrap_or_default();
    let changed = match draft {
        Some(draft) => drafts.insert(id.to_string(), draft.clone()).as_ref() != Some(&draft),
        None => drafts.remove(id).is_some(),
    };
    if changed {
        LocalStorage::set(cx, KEY, &drafts);
    }
}
