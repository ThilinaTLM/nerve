//! One file per Nerve home, `$NERVE_HOME/gpui/local-storage.json`
//! (`NERVE_GPUI_STORAGE` overrides the path), so dev slots and the real home
//! keep separate state, as Electron's per-profile `localStorage` does.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

pub struct Store(PathBuf);

impl Store {
    pub fn for_home(home: &Path) -> Self {
        Self(storage_path(home))
    }

    pub fn read(&mut self) -> Map<String, Value> {
        std::fs::read(&self.0).map_or_else(|_| Map::new(), |bytes| parse(&bytes))
    }

    pub fn write(
        &mut self,
        values: &mut Map<String, Value>,
        _changed: &BTreeSet<String>,
    ) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(values).map_err(|e| e.to_string())?;
        write_atomic(&self.0, &bytes).map_err(|e| format!("{}: {e}", self.0.display()))
    }

    // One app uses the file, so nothing below is shared with another.

    pub fn read_own(&self, _key: &str) -> Option<Value> {
        None
    }

    pub fn write_own(&self, _key: &str, _value: &Value) {}

    pub fn set_open_drafts(&self, _drafts: Vec<String>) {}

    pub fn drafts_open_elsewhere(&self) -> HashSet<String> {
        HashSet::new()
    }
}

/// The stored object, or an empty one when the file is unreadable.
pub(super) fn parse(bytes: &[u8]) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(Value::Object(values)) => values,
        Ok(_) | Err(_) => {
            log::warn!("local storage is not a JSON object; starting empty");
            Map::new()
        }
    }
}

/// The storage file for a Nerve home.
fn storage_path(home: &Path) -> PathBuf {
    std::env::var_os("NERVE_GPUI_STORAGE")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("gpui").join("local-storage.json"))
}

/// Writes `bytes` to `path` through a temporary file, so a crash mid-write
/// leaves the previous file intact.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}
