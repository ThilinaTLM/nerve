//! The page's own `localStorage`, one item per key and Nerve server. All tabs
//! of the browser share it: a write merges with what is stored
//! ([`merge`]), and `storage` events bring in what other tabs write.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashSet};
use std::time::Duration;

use gpui::App;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use wasm_bindgen::JsCast as _;
use wasm_bindgen::closure::Closure;

use super::merge::{changed_entries, merge};
use super::{ChangedElsewhere, LocalStorage};

/// How often a tab repeats that it is open. Browsers slow the timers of
/// hidden tabs down to once a minute.
const OPEN_REFRESH: Duration = Duration::from_secs(60);
/// A tab silent for this long crashed or was closed by the system.
const OPEN_EXPIRES_MS: i64 = 150_000;

pub struct Store {
    prefix: String,
    /// The values as this tab last read or wrote them, to tell its own changes
    /// from those of other tabs.
    synced: Map<String, Value>,
    open_prefix: String,
    /// This page, for as long as it is loaded.
    page: String,
    open_drafts: RefCell<Vec<String>>,
}

/// The drafts open in one tab.
#[derive(Serialize, Deserialize)]
struct OpenDrafts {
    /// Milliseconds since the epoch.
    at: i64,
    drafts: Vec<String>,
}

fn storage() -> Result<web_sys::Storage, String> {
    web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .ok_or_else(|| "the browser blocks it for this page".to_string())
}

/// This tab's storage, which survives a reload.
fn own_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok()?
}

fn read_item(storage: &web_sys::Storage, item: &str) -> Option<Value> {
    serde_json::from_str(&storage.get_item(item).ok()??).ok()
}

/// The stored items whose name starts with `prefix`, by the rest of it.
fn items(prefix: &str) -> Vec<(String, Value)> {
    let Ok(storage) = storage() else {
        return Vec::new();
    };
    (0..storage.length().unwrap_or(0))
        .filter_map(|index| storage.key(index).ok()?)
        .filter_map(|item| {
            let key = item.strip_prefix(prefix)?.to_string();
            Some((key, read_item(&storage, &item)?))
        })
        .collect()
}

impl Store {
    pub fn for_server(origin: &str) -> Self {
        Self {
            prefix: format!("nerve.gpui {origin} "),
            synced: Map::new(),
            open_prefix: format!("nerve.gpui.open {origin} "),
            page: nerve_client::create_id("page"),
            open_drafts: RefCell::default(),
        }
    }

    /// The page's storage needs no admission of a home.
    pub fn ready(&mut self) -> bool {
        true
    }

    pub fn read(&mut self) -> Map<String, Value> {
        self.synced = items(&self.prefix).into_iter().collect();
        self.synced.clone()
    }

    pub fn write(
        &mut self,
        values: &mut Map<String, Value>,
        changed: &BTreeSet<String>,
    ) -> Result<(), String> {
        let storage = storage()?;
        let mut result = Ok(());
        for key in changed {
            let Some(ours) = values.get(key) else {
                continue;
            };
            let item = format!("{}{key}", self.prefix);
            let value = match read_item(&storage, &item) {
                Some(theirs) => merge(self.synced.get(key), ours, &theirs),
                None => ours.clone(),
            };
            if storage.set_item(&item, &value.to_string()).is_err() {
                result = Err("the browser's storage is full".to_string());
                continue;
            }
            self.synced.insert(key.clone(), value.clone());
            values.insert(key.clone(), value);
        }
        result
    }

    /// Takes over what another tab stored under `item`, keeping changes this
    /// tab has not written yet.
    fn receive(
        &mut self,
        item: &str,
        theirs: Value,
        values: &mut Map<String, Value>,
    ) -> Option<ChangedElsewhere> {
        let key = item.strip_prefix(&self.prefix)?;
        let before = values.get(key);
        let value = match before {
            Some(ours) => merge(self.synced.get(key), ours, &theirs),
            None => theirs.clone(),
        };
        let entries = changed_entries(before, &value);
        self.synced.insert(key.to_string(), theirs);
        values.insert(key.to_string(), value);
        Some(ChangedElsewhere {
            key: key.to_string(),
            entries,
        })
    }

    pub fn read_own(&self, key: &str) -> Option<Value> {
        read_item(&own_storage()?, &format!("{}{key}", self.prefix))
    }

    pub fn write_own(&self, key: &str, value: &Value) {
        if let Some(storage) = own_storage() {
            let _ = storage.set_item(&format!("{}{key}", self.prefix), &value.to_string());
        }
    }

    pub fn set_open_drafts(&self, drafts: Vec<String>) {
        if *self.open_drafts.borrow() != drafts {
            self.open_drafts.replace(drafts);
            self.announce();
        }
    }

    fn announce(&self) {
        let open = OpenDrafts {
            at: chrono::Utc::now().timestamp_millis(),
            drafts: self.open_drafts.borrow().clone(),
        };
        if let (Ok(storage), Ok(open)) = (storage(), serde_json::to_string(&open)) {
            let _ = storage.set_item(&format!("{}{}", self.open_prefix, self.page), &open);
        }
    }

    fn withdraw(&self, page: &str) {
        if let Ok(storage) = storage() {
            let _ = storage.remove_item(&format!("{}{page}", self.open_prefix));
        }
    }

    pub fn drafts_open_elsewhere(&self) -> HashSet<String> {
        let now = chrono::Utc::now().timestamp_millis();
        let mut elsewhere = HashSet::new();
        for (page, open) in items(&self.open_prefix) {
            if page == self.page {
                continue;
            }
            match serde_json::from_value::<OpenDrafts>(open) {
                Ok(open) if now - open.at < OPEN_EXPIRES_MS => elsewhere.extend(open.drafts),
                _ => self.withdraw(&page),
            }
        }
        elsewhere
    }
}

/// Follows the other tabs, and writes before the page goes away.
pub fn listen(cx: &mut App) {
    cx.set_global(ChangedElsewhere::default());
    let Some(window) = web_sys::window() else {
        return;
    };
    on::<web_sys::StorageEvent>(&window, "storage", cx, |event, cx| {
        let (Some(item), Some(value)) = (event.key(), event.new_value()) else {
            return;
        };
        let Ok(value) = serde_json::from_str(&value) else {
            return;
        };
        let this = cx.global_mut::<LocalStorage>();
        if let Some(changed) = this.store.receive(&item, value, &mut this.values) {
            cx.set_global(changed);
        }
    });
    on::<web_sys::Event>(&window, "pagehide", cx, |_, cx| {
        LocalStorage::flush_now(cx);
        let store = &cx.global::<LocalStorage>().store;
        store.withdraw(&store.page);
    });
    // The browser can bring a left page back as it was.
    on::<web_sys::Event>(&window, "pageshow", cx, |_, cx| {
        cx.global::<LocalStorage>().store.announce();
    });
    // The last event a phone's browser reliably sends.
    if let Some(document) = window.document() {
        on::<web_sys::Event>(&document, "visibilitychange", cx, |_, cx| {
            LocalStorage::flush_now(cx);
        });
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(OPEN_REFRESH).await;
            cx.update(|cx| cx.global::<LocalStorage>().store.announce());
        }
    })
    .detach();
}

fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(
    target: &web_sys::EventTarget,
    name: &str,
    cx: &App,
    handle: impl Fn(E, &mut App) + 'static,
) {
    let cx = cx.to_async();
    let listener = Closure::<dyn Fn(E)>::new(move |event| cx.update(|cx| handle(event, cx)));
    let _ = target.add_event_listener_with_callback(name, listener.as_ref().unchecked_ref());
    // Listens for as long as the page is loaded.
    listener.forget();
}
