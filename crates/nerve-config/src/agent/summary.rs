//! Display-only projection of each conversation's effective settings. Never an input to
//! resolution. Port of `conversation-summary-cache.ts` and `conversation-summary.ts`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use indexmap::IndexMap;
use nerve_contracts::ConversationAgentSummaries;
use nerve_storage::files::{Durability, WriteOptions, atomic_write, with_path_lock};
use serde_json::{Value, json};

use crate::schema;

#[derive(Default)]
struct State {
    entries: IndexMap<String, Value>,
    loaded: bool,
    mutations: u64,
    dirty: bool,
}

#[derive(Clone)]
pub struct SummaryCache {
    path: PathBuf,
    state: Arc<Mutex<State>>,
}

fn parse(entries: &Value) -> Option<Value> {
    schema::normalize::<ConversationAgentSummaries>(
        &json!({"schemaVersion": 1, "entries": entries}),
    )
    .ok()
}

impl SummaryCache {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            state: Arc::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Missing, corrupt, newer and unreadable files all mean empty.
    pub async fn load(&self) {
        if self.state().loaded {
            return;
        }
        let document = tokio::fs::read(&self.path)
            .await
            .ok()
            .and_then(|bytes| {
                nerve_compat::json::parse(&nerve_compat::text::decode_utf8(&bytes)).ok()
            })
            .and_then(|value| schema::normalize::<ConversationAgentSummaries>(&value).ok());
        let mut state = self.state();
        // Entries set while the disk read was in flight are never replaced.
        if state.mutations == 0
            && let Some(entries) = document.as_ref().and_then(|d| d["entries"].as_object())
        {
            for (id, entry) in entries {
                state.entries.insert(id.clone(), entry.clone());
            }
        }
        state.loaded = true;
    }

    pub fn get(&self, id: &str) -> Option<Value> {
        self.state().entries.get(id).cloned()
    }

    /// Returns whether the stored entry changed; an entry the schema refuses is ignored.
    pub fn set(&self, id: &str, summary: Value) -> bool {
        let Some(mut document) = parse(&json!({id: summary})) else {
            return false;
        };
        let entry = document["entries"][id].take();
        let mut state = self.state();
        let changed = state.entries.get(id) != Some(&entry);
        state.mutations += 1;
        state.entries.insert(id.to_owned(), entry);
        // An entry already held is on disk or pending; writing it again could undo
        // what happens to the file after a flush.
        state.dirty |= changed;
        changed
    }

    pub fn remove(&self, id: &str) -> bool {
        let mut state = self.state();
        state.mutations += 1;
        let removed = state.entries.shift_remove(id).is_some();
        state.dirty |= removed;
        removed
    }

    /// Writes all pending changes; false leaves them pending.
    pub async fn flush(&self) -> bool {
        let cache = self.clone();
        let key = Path::new(&self.path).with_extension("flush-queue");
        with_path_lock(&key, async move {
            let entries = {
                let mut state = cache.state();
                if !state.dirty {
                    return true;
                }
                state.dirty = false;
                state.entries.clone()
            };
            let document = json!({"schemaVersion": 1, "entries": entries});
            let written = match nerve_compat::json::stringify(&document) {
                Ok(text) => {
                    let options = WriteOptions {
                        mode: Some(0o600),
                        durability: Durability::File,
                    };
                    let bytes = format!("{text}\n").into_bytes();
                    atomic_write(&cache.path, bytes, options).await.is_ok()
                }
                Err(_) => false,
            };
            if !written {
                cache.state().dirty = true;
            }
            written
        })
        .await
    }
}
