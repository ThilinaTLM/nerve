//! The user's settings (`settings.get`) with autosave, one per app (the
//! web's `settings-actions.svelte.ts`): edits merge into one pending patch
//! sent after a short pause, a failed patch is kept, and `settings.updated`
//! refreshes the draft while nothing is waiting to be saved.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, Global, Subscription, Task};
use nerve_ui::Tone;
use serde_json::{Map, Value, json};

use super::api::{Method, SettingsApi, daemon_api};
use crate::hub::{Hub, HubEvent};
use crate::notifications::Level;

const DEBOUNCE: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SaveStatus {
    #[default]
    Idle,
    Dirty,
    Saving,
    Saved,
    Error,
}

pub struct SettingsStore {
    hub: Entity<Hub>,
    api: Rc<dyn SettingsApi>,
    draft: Option<Value>,
    pending: Option<Value>,
    in_flight: bool,
    status: SaveStatus,
    /// Why the last save failed.
    error: Option<String>,
    /// The daemon must restart to apply a saved `application` change.
    restart_needed: bool,
    debounce: Option<Task<()>>,
    _subscription: Subscription,
}

struct GlobalStore(Entity<SettingsStore>);

impl Global for GlobalStore {}

/// The app's one store, created when Settings first opens.
pub fn settings_store(hub: &Entity<Hub>, cx: &mut App) -> Entity<SettingsStore> {
    if let Some(store) = cx.try_global::<GlobalStore>()
        && store.0.read(cx).hub == *hub
    {
        return store.0.clone();
    }
    let api = daemon_api(hub, cx);
    let store = cx.new(|cx| SettingsStore::new(hub.clone(), api, cx));
    cx.set_global(GlobalStore(store.clone()));
    store
}

impl SettingsStore {
    pub(crate) fn new(hub: Entity<Hub>, api: Rc<dyn SettingsApi>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.subscribe(&hub, |this, _, event, cx| match event {
            HubEvent::WorkbenchConnected => this.refresh(cx),
            HubEvent::WorkbenchNotice { event_type, data } if event_type == "settings.updated" => {
                this.updated(data["settings"].clone(), cx)
            }
            _ => {}
        });
        let mut this = Self {
            hub,
            api,
            draft: None,
            pending: None,
            in_flight: false,
            status: SaveStatus::Idle,
            error: None,
            restart_needed: false,
            debounce: None,
            _subscription: subscription,
        };
        this.refresh(cx);
        this
    }

    #[cfg(test)]
    pub fn replace_draft(&mut self, settings: Value, cx: &mut Context<Self>) {
        self.updated(settings, cx);
    }

    /// The settings as last read, with the edits made since.
    pub fn draft(&self) -> Option<&Value> {
        self.draft.as_ref()
    }

    /// The nav footer's line, only when the user has something to do: saving
    /// is automatic, so working normally says nothing.
    pub fn notice(&self) -> Option<(Tone, String)> {
        match self.status {
            SaveStatus::Error => Some((
                Tone::Destructive,
                self.error
                    .clone()
                    .unwrap_or_else(|| "Could not save settings".to_string()),
            )),
            _ if self.restart_needed => Some((
                Tone::Warning,
                "Restart the daemon to apply server binding changes.".to_string(),
            )),
            _ => None,
        }
    }

    fn pending_save(&self) -> bool {
        self.pending.is_some() || self.in_flight
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let reply = self.api.call(Method::SettingsGet, json!({}));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(settings) if !this.pending_save() => {
                    this.draft = Some(settings);
                    this.restart_needed = false;
                    this.status = SaveStatus::Idle;
                    this.error = None;
                    cx.notify();
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("settings.get: {e}"),
            });
        })
        .detach();
    }

    /// Another client saved the settings.
    fn updated(&mut self, settings: Value, cx: &mut Context<Self>) {
        if !self.pending_save() && settings.is_object() && self.draft.as_ref() != Some(&settings) {
            self.draft = Some(settings);
            cx.notify();
        }
    }

    /// Changes settings; `immediate` sends at once instead of after a pause.
    pub fn update(&mut self, patch: Value, immediate: bool, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.draft {
            deep_merge(draft, &patch);
        }
        self.pending = Some(merge_patch(self.pending.take(), patch));
        self.status = SaveStatus::Dirty;
        cx.notify();
        if immediate {
            self.flush(cx);
        } else {
            self.debounce = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(DEBOUNCE).await;
                let _ = this.update(cx, |this, cx| this.flush(cx));
            }));
        }
    }

    fn flush(&mut self, cx: &mut Context<Self>) {
        self.debounce = None;
        if self.in_flight {
            return;
        }
        let Some(patch) = self.pending.take() else {
            return;
        };
        self.in_flight = true;
        self.status = SaveStatus::Saving;
        cx.notify();
        let reply = self.api.call(Method::SettingsUpdate, patch.clone());
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                this.in_flight = false;
                match result {
                    Ok(saved) => {
                        this.restart_needed |= patch["application"]
                            .as_object()
                            .is_some_and(|a| !a.is_empty());
                        if this.pending.is_none() {
                            this.draft = Some(saved["settings"].clone());
                            this.status = SaveStatus::Saved;
                            this.error = None;
                        } else {
                            this.flush(cx);
                        }
                    }
                    Err(e) => {
                        let later = this.pending.take().unwrap_or_else(|| json!({}));
                        this.pending = Some(merge_patch(Some(patch), later));
                        this.status = SaveStatus::Error;
                        this.error = Some(e.clone());
                        this.hub.update(cx, |hub, cx| {
                            hub.notify(Level::Error, "Could not save settings", e, cx)
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn deep_merge(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(base), Value::Object(patch)) => {
            for (key, value) in patch {
                deep_merge(base.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (base, patch) => *base = patch.clone(),
    }
}

/// The groups whose edits merge field by field instead of replacing each
/// other (the web's `mergeSettingsPatch`).
const NESTED: [&str; 11] = [
    "application",
    "application/network",
    "application/diagnostics",
    "application/daemon",
    "application/electron",
    "ui",
    "speech",
    "desktop",
    "notifications",
    "notifications/events",
    // Dictation's fields are saved one by one; the web lacks this and can
    // drop one of two quick edits.
    "transcription",
];

fn merge_patch(base: Option<Value>, patch: Value) -> Value {
    fn merge(
        base: Map<String, Value>,
        patch: Map<String, Value>,
        path: &str,
    ) -> Map<String, Value> {
        let mut out = base;
        for (key, value) in patch {
            let path = if path.is_empty() {
                key.clone()
            } else {
                format!("{path}/{key}")
            };
            let value = match (out.remove(&key), value) {
                (Some(Value::Object(old)), Value::Object(new))
                    if NESTED.contains(&path.as_str()) =>
                {
                    Value::Object(merge(old, new, &path))
                }
                (_, value) => value,
            };
            out.insert(key, value);
        }
        out
    }
    let object = |v: Value| match v {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    Value::Object(merge(
        base.map(object).unwrap_or_default(),
        object(patch),
        "",
    ))
}

#[cfg(test)]
#[path = "tests/store.rs"]
mod tests;
