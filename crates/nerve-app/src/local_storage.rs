//! The client's `localStorage`: a small key-value store for UI state that
//! is fine to lose (dock layout, UI size, theme, project recency, composer
//! drafts). Never store anything critical here.
//!
//! Kept in a file per Nerve home on the desktop and in the page's own
//! `localStorage` in a browser ([`Store`]), where several tabs share it: each
//! writes only what it changed. A store that cannot be read starts empty, and
//! a value that no longer deserialises reads as missing and is replaced on the
//! next write. Writes are batched, and flushed when the app quits or the page
//! is hidden. On the desktop they wait until the daemon admitted the home.

use std::collections::{BTreeSet, HashSet};

#[cfg(not(target_family = "wasm"))]
use std::path::Path;
use std::time::Duration;

use gpui::{App, Global, Task};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

#[cfg_attr(target_family = "wasm", path = "local_storage/browser.rs")]
mod file;
#[cfg(any(test, target_family = "wasm"))]
mod merge;

use file::Store;

/// How long writes are batched before they reach the disk.
const FLUSH_DELAY: Duration = Duration::from_millis(400);

pub struct LocalStorage {
    store: Store,
    values: Map<String, Value>,
    /// Keys changed since the last write.
    changed: BTreeSet<String>,
    flush: Option<Task<()>>,
}

impl Global for LocalStorage {}

/// Another browser tab changed these entries of the value under `key`;
/// observe it as a global. Never set on the desktop.
#[derive(Default)]
pub struct ChangedElsewhere {
    pub key: String,
    pub entries: BTreeSet<String>,
}

impl Global for ChangedElsewhere {}

impl LocalStorage {
    /// Loads the storage for `home` and flushes it when the app quits.
    #[cfg(not(target_family = "wasm"))]
    pub fn init(home: &Path, cx: &mut App) {
        Self::init_with(Store::for_home(home), cx);
    }

    /// Loads the storage kept in `dir` for a daemon on another machine: no
    /// home has to admit it first.
    #[cfg(not(target_family = "wasm"))]
    pub fn init_remote(dir: &Path, cx: &mut App) {
        Self::init_with(Store::for_remote(dir), cx);
    }

    /// Loads the page's storage for the server at `origin`.
    #[cfg(target_family = "wasm")]
    pub fn init_browser(origin: &str, cx: &mut App) {
        Self::init_with(Store::for_server(origin), cx);
        file::listen(cx);
    }

    fn init_with(mut store: Store, cx: &mut App) {
        let values = store.read();
        cx.set_global(Self {
            store,
            values,
            changed: BTreeSet::new(),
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
        decode(key, cx.try_global::<Self>()?.values.get(key)?.clone())
    }

    /// Like [`get`](Self::get), but prefers what this browser tab stored with
    /// [`set_own`](Self::set_own) before it was reloaded.
    pub fn get_own<T: DeserializeOwned>(cx: &App, key: &str) -> Option<T> {
        let own = cx.try_global::<Self>()?.store.read_own(key);
        own.and_then(|value| decode(key, value))
            .or_else(|| Self::get(cx, key))
    }

    /// Stores state each browser tab has for itself. New tabs start from the
    /// newest.
    pub fn set_own<T: Serialize + ?Sized>(cx: &mut App, key: &str, value: &T) {
        if let (Some(this), Ok(value)) = (cx.try_global::<Self>(), serde_json::to_value(value)) {
            this.store.write_own(key, &value);
        }
        Self::set(cx, key, value);
    }

    /// Tells the other browser tabs which new-conversation drafts are open in
    /// this one.
    pub fn set_open_drafts(cx: &App, drafts: Vec<String>) {
        if let Some(this) = cx.try_global::<Self>() {
            this.store.set_open_drafts(drafts);
        }
    }

    /// The new-conversation drafts open in other browser tabs.
    pub fn drafts_open_elsewhere(cx: &App) -> HashSet<String> {
        cx.try_global::<Self>()
            .map(|this| this.store.drafts_open_elsewhere())
            .unwrap_or_default()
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
            this.changed.insert(key.to_string());
            Self::schedule(cx);
        }
    }

    fn schedule(cx: &mut App) {
        let this = cx.global_mut::<Self>();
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
        if this.changed.is_empty() {
            return;
        }
        let this = cx.global_mut::<Self>();
        if !this.store.ready() {
            return;
        }
        let changed = std::mem::take(&mut this.changed);
        if let Err(e) = this.store.write(&mut this.values, &changed) {
            tracing::warn!("saving local storage: {e}");
        }
    }
}

fn decode<T: DeserializeOwned>(key: &str, value: Value) -> Option<T> {
    serde_json::from_value(value)
        .inspect_err(|e| tracing::warn!("local storage {key}: {e}; ignoring it"))
        .ok()
}

#[cfg(test)]
#[path = "tests/local_storage.rs"]
mod tests;
