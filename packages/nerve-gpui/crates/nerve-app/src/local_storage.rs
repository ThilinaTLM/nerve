//! The client's `localStorage`: a small key-value store for UI state that
//! is fine to lose (dock layout, UI size, theme, project recency, composer
//! drafts). Never store anything critical here.
//!
//! One JSON object, kept in a file per Nerve home on the desktop and in the
//! page's own `localStorage` in a browser ([`Store`]). A store that cannot be
//! read starts empty, and a value that no longer deserialises reads as missing
//! and is replaced on the next write. Writes are batched, and flushed when the
//! app quits.

#[cfg(not(target_family = "wasm"))]
use std::path::Path;
use std::time::Duration;

use gpui::{App, Global, Task};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

#[cfg_attr(target_family = "wasm", path = "local_storage/browser.rs")]
mod file;

use file::Store;

/// How long writes are batched before they reach the disk.
const FLUSH_DELAY: Duration = Duration::from_millis(400);

pub struct LocalStorage {
    store: Store,
    values: Map<String, Value>,
    dirty: bool,
    flush: Option<Task<()>>,
}

impl Global for LocalStorage {}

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

impl LocalStorage {
    /// Loads the storage for `home` and flushes it when the app quits.
    #[cfg(not(target_family = "wasm"))]
    pub fn init(home: &Path, cx: &mut App) {
        Self::init_with(Store::for_home(home), cx);
    }

    /// Loads the page's storage for the server at `origin`.
    #[cfg(target_family = "wasm")]
    pub fn init_browser(origin: &str, cx: &mut App) {
        Self::init_with(Store::for_server(origin), cx);
    }

    fn init_with(store: Store, cx: &mut App) {
        let values = store.read().map_or_else(Map::new, |bytes| parse(&bytes));
        cx.set_global(Self {
            store,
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
        let bytes = match serde_json::to_vec_pretty(&this.values) {
            Ok(bytes) => bytes,
            Err(e) => return log::warn!("serialising local storage: {e}"),
        };
        let this = cx.global_mut::<Self>();
        this.dirty = false;
        if let Err(e) = this.store.write(&bytes) {
            log::warn!("saving local storage: {e}");
        }
    }
}

#[cfg(test)]
#[path = "tests/local_storage.rs"]
mod tests;
