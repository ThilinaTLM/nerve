//! Which completions the user picked, decaying with a 30 day half-life.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use nerve_storage::files::{Durability, WriteOptions, atomic_write};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::AsyncReadExt;
use tokio::sync::Mutex;

const MAX_BYTES: usize = 256 * 1024;
const MAX_ENTRIES: usize = 1000;
const HALF_LIFE_MS: f64 = 30.0 * 24.0 * 60.0 * 60.0 * 1000.0;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    project_id: String,
    id: String,
    count: f64,
    last_used: f64,
}

pub(super) type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

pub(super) struct UsageStore {
    directory: PathBuf,
    now: Clock,
    /// `None` until the file was read.
    entries: Mutex<Option<Vec<Entry>>>,
}

impl UsageStore {
    pub(super) fn new(home: PathBuf, now: Clock) -> Self {
        Self {
            directory: home.join("cache"),
            now,
            entries: Mutex::new(None),
        }
    }

    fn path(&self) -> PathBuf {
        self.directory.join("completion-usage.json")
    }

    fn decayed(&self, entry: &Entry) -> f64 {
        let age = ((self.now)() as f64 - entry.last_used).max(0.0);
        entry.count * 2f64.powf(-age / HALF_LIFE_MS)
    }

    pub(super) async fn scores(&self, project_id: &str) -> HashMap<String, f64> {
        let mut guard = self.entries.lock().await;
        if guard.is_none() {
            *guard = Some(self.load().await);
        }
        guard
            .iter()
            .flatten()
            .filter(|entry| entry.project_id == project_id)
            .map(|entry| (entry.id.clone(), self.decayed(entry)))
            .collect()
    }

    /// Usage is optional: a read-only home must not break a selection.
    pub(super) async fn record(&self, project_id: &str, id: &str) {
        let len = nerve_compat::utf16::len;
        if project_id.is_empty() || id.is_empty() || len(project_id) > 256 || len(id) > 2048 {
            return;
        }
        let mut guard = self.entries.lock().await;
        let mut entries = match guard.take() {
            Some(entries) => entries,
            None => self.load().await,
        };
        let previous = entries
            .iter()
            .position(|entry| entry.project_id == project_id && entry.id == id)
            .map(|at| entries.remove(at));
        let next = Entry {
            project_id: project_id.to_owned(),
            id: id.to_owned(),
            count: (previous.map_or(0.0, |entry| self.decayed(&entry)) + 1.0).min(100.0),
            last_used: (self.now)() as f64,
        };
        entries.retain(|entry| self.decayed(entry) >= 0.01);
        entries.insert(0, next);
        entries.sort_by(|a, b| {
            b.last_used
                .total_cmp(&a.last_used)
                .then_with(|| nerve_compat::order::locale_compare(&a.id, &b.id))
        });
        entries.truncate(MAX_ENTRIES);
        #[derive(Serialize)]
        struct File<'a> {
            version: u8,
            entries: &'a [Entry],
        }
        let json = loop {
            let file = File {
                version: 1,
                entries: &entries,
            };
            match nerve_compat::json::stringify(&file) {
                Ok(json) if json.len() <= MAX_BYTES => break Some(json),
                Ok(json) if entries.is_empty() => break Some(json),
                Ok(_) => {
                    entries.pop();
                }
                Err(_) => break None,
            }
        };
        *guard = Some(entries);
        if let Some(json) = json
            && tokio::fs::create_dir_all(&self.directory).await.is_ok()
        {
            let options = WriteOptions {
                mode: Some(0o600),
                durability: Durability::None,
            };
            let _ = atomic_write(&self.path(), json.into_bytes(), options).await;
        }
    }

    /// A missing, corrupt or oversized history is neutral.
    async fn load(&self) -> Vec<Entry> {
        let Ok(file) = tokio::fs::File::open(self.path()).await else {
            return Vec::new();
        };
        let mut raw = Vec::new();
        if file
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut raw)
            .await
            .is_err()
            || raw.len() > MAX_BYTES
        {
            return Vec::new();
        }
        let Ok(data) = nerve_compat::json::parse(&String::from_utf8_lossy(&raw)) else {
            return Vec::new();
        };
        if data["version"].as_f64() != Some(1.0) {
            return Vec::new();
        }
        let now = (self.now)() as f64;
        let len = nerve_compat::utf16::len;
        let mut seen = HashSet::new();
        data["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .take(MAX_ENTRIES)
            .filter_map(|value: &Value| serde_json::from_value::<Entry>(value.clone()).ok())
            .filter(|entry| {
                !entry.project_id.is_empty()
                    && len(&entry.project_id) <= 256
                    && !entry.id.is_empty()
                    && len(&entry.id) <= 2048
                    && entry.count > 0.0
                    && entry.count <= 100.0
                    && entry.last_used >= 0.0
                    && entry.last_used <= now
                    && seen.insert((entry.project_id.clone(), entry.id.clone()))
            })
            .collect()
    }
}
