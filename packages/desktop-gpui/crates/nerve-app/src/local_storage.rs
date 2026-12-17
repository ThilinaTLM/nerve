//! The client's `localStorage`: a small key-value store for UI state that
//! is fine to lose (dock layout, UI size, theme, project recency, composer
//! drafts). Never store anything critical here.
//!
//! One JSON object per Nerve home, `$NERVE_HOME/gpui/local-storage.json`
//! (`NERVE_GPUI_STORAGE` overrides the path), so dev slots and the real home
//! keep separate state, as Electron's per-profile `localStorage` does. A file
//! that cannot be read starts empty, and a value that no longer deserialises
//! reads as missing and is replaced on the next write. Writes are batched and
//! atomic (temporary file, then rename), and flushed when the app quits.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, Global, Task};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

/// How long writes are batched before they reach the disk.
const FLUSH_DELAY: Duration = Duration::from_millis(400);

pub struct LocalStorage {
    path: Option<PathBuf>,
    values: Map<String, Value>,
    dirty: bool,
    flush: Option<Task<()>>,
}

impl Global for LocalStorage {}

/// The storage file for a Nerve home.
pub fn storage_path(home: &Path) -> PathBuf {
    std::env::var_os("NERVE_GPUI_STORAGE")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("gpui").join("local-storage.json"))
}

/// The stored object, or an empty one when the file is missing or unreadable.
fn parse(bytes: &[u8]) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(Value::Object(values)) => values,
        Ok(_) | Err(_) => {
            log::warn!("local storage is not a JSON object; starting empty");
            Map::new()
        }
    }
}

/// Writes `bytes` to `path` through a temporary file, so a crash mid-write
/// leaves the previous file intact.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

impl LocalStorage {
    /// Loads the storage for `home` and flushes it when the app quits.
    pub fn init(home: &Path, cx: &mut App) {
        let path = storage_path(home);
        let values = match std::fs::read(&path) {
            Ok(bytes) => parse(&bytes),
            Err(_) => Map::new(),
        };
        cx.set_global(Self {
            path: Some(path),
            values,
            dirty: false,
            flush: None,
        });
        cx.on_app_quit(|cx| {
            Self::flush_now(cx);
            async {}
        })
        .detach();
    }

    /// The value under `key`, or `None` when it is missing or no longer has
    /// the shape of `T`.
    pub fn get<T: DeserializeOwned>(cx: &App, key: &str) -> Option<T> {
        let value = cx.try_global::<Self>()?.values.get(key)?;
        serde_json::from_value(value.clone())
            .inspect_err(|e| log::warn!("local storage {key}: {e}; ignoring it"))
            .ok()
    }

    pub fn set<T: Serialize + ?Sized>(cx: &mut App, key: &str, value: &T) {
        let Ok(value) = serde_json::to_value(value) else {
            return;
        };
        if !cx.has_global::<Self>() {
            return;
        }
        let this = cx.global_mut::<Self>();
        if this.values.get(key) != Some(&value) {
            this.values.insert(key.to_string(), value);
            Self::schedule(cx);
        }
    }

    fn schedule(cx: &mut App) {
        let this = cx.global_mut::<Self>();
        this.dirty = true;
        if this.flush.is_some() {
            return;
        }
        let task = cx.spawn(async move |cx| {
            cx.background_executor().timer(FLUSH_DELAY).await;
            cx.update(|cx| {
                cx.global_mut::<Self>().flush = None;
                Self::flush_now(cx);
            });
        });
        cx.global_mut::<Self>().flush = Some(task);
    }

    /// Writes pending changes now.
    pub fn flush_now(cx: &mut App) {
        let Some(this) = cx.try_global::<Self>() else {
            return;
        };
        if !this.dirty {
            return;
        }
        let Some(path) = this.path.clone() else {
            return;
        };
        let bytes = match serde_json::to_vec_pretty(&this.values) {
            Ok(bytes) => bytes,
            Err(e) => return log::warn!("serialising local storage: {e}"),
        };
        cx.global_mut::<Self>().dirty = false;
        if let Err(e) = write_atomic(&path, &bytes) {
            log::warn!("saving local storage to {}: {e}", path.display());
        }
    }
}

#[cfg(test)]
#[path = "tests/local_storage.rs"]
mod tests;
