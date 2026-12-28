//! What the two voice pages read from the daemon: the pack catalog (kept
//! current by `packs.changed`), the engine's status and the download actions.

use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use gpui::{App, Context, Entity, Subscription};
use serde_json::{Value, json};

use super::model::text;
use crate::hub::{Hub, HubEvent};
use crate::settings::api::{Method, SettingsApi};
use crate::settings::store::SettingsStore;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    Dictation,
    ReadAloud,
}

pub struct Catalog {
    feature: Feature,
    api: Rc<dyn SettingsApi>,
    store: Entity<SettingsStore>,
    pub packs: Vec<Value>,
    pub loading: bool,
    /// Errors by what they are about (`load`, `engine` or a pack id). One
    /// stays until the user acts on the same thing again or dismisses it.
    pub errors: BTreeMap<String, String>,
    /// `transcription.status`, or `speech.status`.
    pub status: Option<Value>,
    /// Whether the ChatGPT sign-in is connected; `None` while unknown.
    pub connected: Option<bool>,
    generation: u64,
    status_generation: u64,
    /// Packs changed since the latest `packs.list` was requested.
    changed: HashSet<String>,
    _subscription: Subscription,
}

impl Catalog {
    pub fn new(
        feature: Feature,
        hub: &Entity<Hub>,
        api: Rc<dyn SettingsApi>,
        store: Entity<SettingsStore>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.subscribe(hub, |this: &mut Self, _, event, cx| match event {
            HubEvent::Connected | HubEvent::WorkbenchConnected => this.load(cx),
            HubEvent::WorkbenchNotice { event_type, data } => this.notice(event_type, data, cx),
            _ => {}
        });
        let mut this = Self {
            feature,
            api,
            store,
            packs: Vec::new(),
            loading: true,
            errors: BTreeMap::new(),
            status: None,
            connected: None,
            generation: 0,
            status_generation: 0,
            changed: HashSet::new(),
            _subscription: subscription,
        };
        this.load(cx);
        this
    }

    fn notice(&mut self, event: &str, data: &Value, cx: &mut Context<Self>) {
        match (event, self.feature) {
            ("packs.changed", _) if data["pack"].is_object() => {
                self.upsert(data["pack"].clone(), cx)
            }
            ("transcription.changed", Feature::Dictation) => self.set_status(data.clone(), cx),
            ("speech.changed", Feature::ReadAloud) if data["status"].is_object() => {
                self.set_status(data["status"].clone(), cx)
            }
            ("auth.providers_changed", Feature::Dictation) => self.load_connected(cx),
            _ => {}
        }
    }

    fn set_status(&mut self, status: Value, cx: &mut Context<Self>) {
        self.status_generation += 1;
        self.status = Some(status);
        cx.notify();
    }

    /// Reads the status with `method`; a later status wins over its reply.
    fn request_status(&mut self, method: Method, cx: &mut Context<Self>) {
        self.status_generation += 1;
        let generation = self.status_generation;
        let reply = self.api.call(method, json!({}));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(mut reply) if this.status_generation == generation => {
                    this.status = Some(match this.feature {
                        Feature::Dictation => reply,
                        Feature::ReadAloud => reply["status"].take(),
                    });
                    cx.notify();
                }
                Ok(_) => {}
                Err(error) if matches!(method, Method::SpeechStatus) => {
                    this.fail("load", error, cx)
                }
                Err(error) if matches!(method, Method::TranscriptionStatus) => {
                    tracing::warn!("transcription.status: {error}")
                }
                Err(error) => this.fail("engine", error, cx),
            });
        })
        .detach();
    }

    pub fn refresh_status(&mut self, cx: &mut Context<Self>) {
        let method = match self.feature {
            Feature::Dictation => Method::TranscriptionStatus,
            Feature::ReadAloud => Method::SpeechStatus,
        };
        self.request_status(method, cx);
    }

    pub fn unload(&mut self, cx: &mut Context<Self>) {
        self.errors.remove("engine");
        let method = match self.feature {
            Feature::Dictation => Method::TranscriptionUnload,
            Feature::ReadAloud => Method::SpeechUnload,
        };
        self.request_status(method, cx);
        cx.notify();
    }

    fn load_connected(&mut self, cx: &mut Context<Self>) {
        let reply = self.api.call(Method::ProvidersList, json!({}));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(value) => {
                    this.connected = Some(value["providers"].as_array().is_some_and(|list| {
                        list.iter().any(|p| {
                            p["provider"] == "openai-codex"
                                && p["configured"] == true
                                && p["credentialType"] == "oauth"
                        })
                    }));
                    cx.notify();
                }
                Err(error) => tracing::warn!("auth.providers.list: {error}"),
            });
        })
        .detach();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.changed.clear();
        let reply = self.api.call(Method::PacksList, json!({}));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(value) => {
                        let mut packs = value["packs"].as_array().cloned().unwrap_or_default();
                        for pack in &mut packs {
                            let id = text(pack, "id");
                            if this.changed.contains(id)
                                && let Some(newer) = this.packs.iter().find(|p| p["id"] == id)
                            {
                                *pack = newer.clone();
                            }
                        }
                        this.packs = packs;
                        this.errors.remove("load");
                    }
                    Err(error) => this.fail("load", error, cx),
                }
                cx.notify();
            });
        })
        .detach();
        self.refresh_status(cx);
        if self.feature == Feature::Dictation {
            self.load_connected(cx);
        }
    }

    fn fail(&mut self, subject: &str, error: String, cx: &mut Context<Self>) {
        self.errors.insert(subject.into(), error);
        cx.notify();
    }

    fn upsert(&mut self, pack: Value, cx: &mut Context<Self>) {
        let id = text(&pack, "id").to_string();
        if id.is_empty() {
            return;
        }
        match self.packs.iter_mut().find(|p| p["id"] == id.as_str()) {
            Some(slot) => *slot = pack,
            None => self.packs.push(pack),
        }
        self.changed.insert(id);
        cx.notify();
    }

    /// The daemon runs one download at a time.
    pub fn downloading(&self) -> bool {
        self.packs.iter().any(|p| p["status"] == "downloading")
    }

    /// Runs a pack action, then saves `then` to the settings. The save happens
    /// even if the page closes meanwhile.
    fn act(&mut self, method: Method, id: &str, then: Option<Value>, cx: &mut Context<Self>) {
        self.errors.remove(id);
        let reply = self.api.call(method, json!({ "id": id }));
        let store = self.store.clone();
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            if result.is_ok()
                && let Some(patch) = then
            {
                store.update(cx, |store, cx| store.update(patch, true, cx));
            }
            let _ = this.update(cx, |this, cx| match result {
                Ok(value) => this.upsert(value["pack"].clone(), cx),
                Err(error) => this.fail(&id, error, cx),
            });
        })
        .detach();
        cx.notify();
    }

    fn settings_patch(&self, patch: Value) -> Value {
        match self.feature {
            Feature::Dictation => json!({ "transcription": patch }),
            Feature::ReadAloud => json!({ "speech": patch }),
        }
    }

    /// Saves a change of this page's settings at once.
    pub fn save(&self, patch: Value, cx: &mut App) {
        let patch = self.settings_patch(patch);
        self.store
            .update(cx, |store, cx| store.update(patch, true, cx));
    }

    /// Downloads the model, chooses it and turns the feature on.
    pub fn download(&mut self, id: &str, cx: &mut Context<Self>) {
        let patch = match self.feature {
            Feature::Dictation => {
                json!({ "enabled": true, "model": super::model::local(id) })
            }
            Feature::ReadAloud => {
                json!({ "enabled": true, "engine": { "kind": "local", "pack": id } })
            }
        };
        let then = self.settings_patch(patch);
        self.act(Method::PacksInstall, id, Some(then), cx);
    }

    /// Cancels the download; `turn_off` when it was the model in effect.
    pub fn cancel(&mut self, id: &str, turn_off: bool, cx: &mut Context<Self>) {
        let then = turn_off.then(|| self.settings_patch(json!({ "enabled": false })));
        self.act(Method::PacksCancel, id, then, cx);
    }

    /// Deletes the model; `turn_off` when it was the model in effect.
    pub fn remove(&mut self, id: &str, turn_off: bool, cx: &mut Context<Self>) {
        let then = turn_off.then(|| self.settings_patch(json!({ "enabled": false })));
        self.act(Method::PacksRemove, id, then, cx);
    }
}

#[cfg(test)]
#[path = "tests/catalog.rs"]
mod tests;
