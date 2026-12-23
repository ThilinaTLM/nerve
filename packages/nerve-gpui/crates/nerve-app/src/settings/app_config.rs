//! The application configuration (`applicationConfiguration.get`/`update`),
//! shared by Remote access and Advanced.
//!
//! The daemon takes no revision for it, so a save first reads it again: when a
//! setting being saved was changed elsewhere since the page read it, nothing
//! is written and the new values are shown.

use std::collections::VecDeque;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, Focusable as _, IntoElement, Subscription,
    Window,
};
use nerve_ui::TextArea;
use nerve_ui::components::Callout;
use nerve_ui::prelude::*;
use nerve_ui::theme::Tone;
use serde_json::{Value, json};

use super::api::{Method, SettingsApi};
use super::documents::AgentDocuments;
use crate::hub::{Hub, HubEvent};

pub const CONFLICT: &str = "Configuration conflict. Review and try again.";

/// One setting as the page shows it.
pub struct Leaf {
    /// The saved value, or the active one when something else fixes it.
    pub value: Value,
    pub editable: bool,
    /// "Set by X." for a setting fixed by a flag or environment variable.
    pub locked: Option<String>,
}

impl Leaf {
    pub fn on(&self) -> bool {
        self.value.as_bool().unwrap_or(false)
    }

    /// The value as field text.
    pub fn text(&self) -> String {
        match &self.value {
            Value::String(text) => text.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        }
    }
}

/// A setting a save changes, as `(group, key)` of the snapshot's `application`.
pub type Key = (&'static str, &'static str);

pub fn leaf(snapshot: &Value, (group, key): Key) -> Option<Leaf> {
    let leaf = snapshot["application"][group].get(key)?;
    let editable = leaf["editable"].as_bool().unwrap_or(false);
    let locked = (!editable).then(|| {
        let source = &leaf["source"];
        let name = source["name"].as_str().or(source["kind"].as_str());
        format!("Set by {}.", name.unwrap_or("this run"))
    });
    Some(Leaf {
        value: leaf[if editable {
            "savedValue"
        } else {
            "activeValue"
        }]
        .clone(),
        editable,
        locked,
    })
}

/// Whether saved values in `groups` (all when empty) wait for a restart of the
/// daemon, or of the desktop app.
pub fn pending_restarts(snapshot: &Value, groups: &[&str]) -> (bool, bool) {
    let mut pending = (false, false);
    let Some(application) = snapshot["application"].as_object() else {
        return pending;
    };
    for (_, settings) in application
        .iter()
        .filter(|(group, _)| groups.is_empty() || groups.contains(&group.as_str()))
    {
        for leaf in settings.as_object().into_iter().flat_map(|s| s.values()) {
            if leaf["pendingRestart"] == true {
                pending.0 |= leaf["restartTarget"] == "daemon";
                pending.1 |= leaf["restartTarget"] == "desktop";
            }
        }
    }
    pending
}

/// A setting and the saved value the user saw when changing it.
pub type Seen = (Key, Value);

fn saved(snapshot: &Value, (group, key): Key) -> &Value {
    &snapshot["application"][group][key]["savedValue"]
}

struct Save {
    patch: Value,
    seen: Vec<Seen>,
}

/// A save failed or conflicted: these settings were not written.
pub struct NotSaved(pub Vec<Key>);

impl EventEmitter<NotSaved> for AppConfig {}

/// A text field bound to one setting. It shows the saved value unless the
/// user is editing it or the edit is being saved.
pub struct Field {
    pub key: Key,
    pub input: Entity<TextArea>,
    /// The saved value the field's text is based on: what a save has seen.
    filled: Value,
}

impl Field {
    pub fn new(key: Key, input: Entity<TextArea>) -> Self {
        Self {
            key,
            input,
            filled: Value::Null,
        }
    }

    /// Follows the saved value, leaving an edit in progress alone.
    pub fn sync(&mut self, config: &Entity<AppConfig>, window: &Window, cx: &mut App) {
        let Some(leaf) = config.read(cx).leaf(self.key) else {
            return;
        };
        if config.read(cx).pending(self.key) {
            return;
        }
        let same = self.input.read(cx).text() == leaf.text();
        if same {
            self.filled = leaf.value;
        } else if !self.input.focus_handle(cx).is_focused(window) {
            self.revert(config, cx);
        }
    }

    /// Shows the saved value, dropping what was typed.
    pub fn revert(&mut self, config: &Entity<AppConfig>, cx: &mut App) {
        let Some(leaf) = config.read(cx).leaf(self.key) else {
            return;
        };
        self.input
            .update(cx, |input, cx| input.load_document(leaf.text(), cx));
        self.filled = leaf.value;
    }

    /// Saves what was typed. `parse` rejects what is not allowed, which gives
    /// way to the saved value.
    pub fn commit(
        &mut self,
        config: &Entity<AppConfig>,
        parse: impl FnOnce(&str) -> Option<Value>,
        patch: impl FnOnce(&Value) -> Value,
        cx: &mut App,
    ) {
        let Some(leaf) = config.read(cx).leaf(self.key) else {
            return;
        };
        match parse(self.input.read(cx).text().trim()) {
            Some(value) if leaf.editable => {
                if value != self.filled {
                    let patch = patch(&value);
                    let seen = vec![(self.key, std::mem::replace(&mut self.filled, value))];
                    config.update(cx, |config, cx| config.save(patch, seen, cx));
                }
            }
            _ => self.revert(config, cx),
        }
    }
}

pub struct AppConfig {
    api: Rc<dyn SettingsApi>,
    pub hub: Entity<Hub>,
    pub snapshot: Option<Value>,
    pub error: Option<String>,
    /// Saves run one after the other; the first is in flight.
    queue: VecDeque<Save>,
    /// Counts what replaced the snapshot; a load that started before is old.
    version: u64,
    _subscriptions: [Subscription; 2],
}

impl AppConfig {
    pub fn new(documents: &Entity<AgentDocuments>, cx: &mut App) -> Entity<Self> {
        let api = documents.read(cx).api();
        let hub = documents.read(cx).hub().clone();
        cx.new(|cx| {
            let connection = hub.read(cx).connection.clone();
            let subscriptions = [
                cx.subscribe(&hub, |this: &mut Self, _, event, cx| match event {
                    HubEvent::Connected | HubEvent::WorkbenchConnected => this.load(cx),
                    HubEvent::WorkbenchNotice { event_type, data }
                        if event_type == "applicationConfiguration.updated" =>
                    {
                        this.replace(data["snapshot"].clone());
                        cx.notify();
                    }
                    _ => {}
                }),
                cx.observe(&connection, |_, _, cx| cx.notify()),
            ];
            let mut this = Self {
                api,
                hub,
                snapshot: None,
                error: None,
                queue: VecDeque::new(),
                version: 0,
                _subscriptions: subscriptions,
            };
            this.load(cx);
            this
        })
    }

    pub fn leaf(&self, key: Key) -> Option<Leaf> {
        leaf(self.snapshot.as_ref()?, key)
    }

    fn replace(&mut self, snapshot: Value) {
        self.version += 1;
        self.snapshot = Some(snapshot);
    }

    /// A save of `key` is waiting or in flight.
    pub fn pending(&self, key: Key) -> bool {
        self.queue
            .iter()
            .any(|save| save.seen.iter().any(|seen| seen.0 == key))
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.version += 1;
        let version = self.version;
        let reply = self
            .api
            .call(Method::ApplicationConfigurationGet, json!({}));
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| {
                // A save or an update event since then is newer.
                if this.version != version {
                    return;
                }
                match reply {
                    Ok(snapshot) => {
                        this.snapshot = Some(snapshot);
                        this.error = None;
                    }
                    Err(error) => {
                        this.error = Some(format!("Could not load configuration: {error}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The saved value of `key` as the page shows it now.
    pub fn seen(&self, key: Key) -> Seen {
        let value = self
            .snapshot
            .as_ref()
            .map_or(&Value::Null, |s| saved(s, key));
        (key, value.clone())
    }

    /// Saves `patch`, which changes the settings in `seen`.
    pub fn save(&mut self, patch: Value, seen: Vec<Seen>, cx: &mut Context<Self>) {
        if self.snapshot.is_none() {
            return;
        }
        self.error = None;
        self.queue.push_back(Save { patch, seen });
        if self.queue.len() == 1 {
            self.send(cx);
        }
        cx.notify();
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let Some(save) = self.queue.front() else {
            return;
        };
        let (patch, seen) = (save.patch.clone(), save.seen.clone());
        let api = self.api.clone();
        let read = api.call(Method::ApplicationConfigurationGet, json!({}));
        cx.spawn(async move |this, cx| {
            let result = match read.await {
                Ok(now) if seen.iter().any(|(key, value)| saved(&now, *key) != value) => {
                    Err((Some(now), CONFLICT.to_string()))
                }
                Ok(_) => api
                    .call(Method::ApplicationConfigurationUpdate, patch)
                    .await
                    .map_err(|e| (None, format!("Could not save configuration: {e}"))),
                Err(error) => Err((None, format!("Could not save configuration: {error}"))),
            };
            let _ = this.update(cx, |this, cx| this.sent(result, cx));
        })
        .detach();
    }

    fn sent(&mut self, result: Result<Value, (Option<Value>, String)>, cx: &mut Context<Self>) {
        let done = self.queue.pop_front();
        match result {
            Ok(snapshot) => {
                // What this save wrote is what later ones have now seen.
                let written: Vec<Key> = done
                    .iter()
                    .flat_map(|d| d.seen.iter().map(|s| s.0))
                    .collect();
                for (key, value) in self.queue.iter_mut().flat_map(|s| s.seen.iter_mut()) {
                    if written.contains(key) {
                        *value = saved(&snapshot, *key).clone();
                    }
                }
                self.replace(snapshot);
                self.send(cx);
            }
            Err((now, error)) => {
                if let Some(now) = now {
                    self.replace(now);
                }
                // Later saves were made on top of this one.
                let dropped = done
                    .iter()
                    .chain(&self.queue)
                    .flat_map(|save| save.seen.iter().map(|seen| seen.0))
                    .collect();
                self.queue.clear();
                self.error = Some(error);
                cx.emit(NotSaved(dropped));
            }
        }
        cx.notify();
    }

    /// The failed load or save, then what waits for a restart.
    pub fn notices(&self, groups: &[&str], cx: &App) -> Vec<(&'static str, gpui::AnyElement)> {
        let mut blocks = Vec::new();
        if let Some(error) = &self.error {
            blocks.push((
                "",
                Callout::new("configuration-error", Tone::Destructive, error.clone())
                    .into_any_element(),
            ));
        }
        let (daemon, desktop) = self
            .snapshot
            .as_ref()
            .map_or((false, false), |s| pending_restarts(s, groups));
        if daemon || desktop {
            let text = [
                daemon.then_some("Changes saved. Restart the daemon to apply them."),
                desktop.then_some("Restart Nerve to apply desktop changes."),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
            let mut callout = Callout::new("configuration-restart", Tone::Warning, text);
            let connection = self.hub.read(cx).connection.clone();
            if daemon && connection.read(cx).owns_daemon() {
                callout = callout.action(
                    Button::new("configuration-restart-daemon", "Restart daemon")
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .on_click(move |_, _, cx| connection.read(cx).restart_daemon()),
                );
            }
            blocks.push(("", callout.into_any_element()));
        }
        blocks
    }
}

#[cfg(test)]
#[path = "tests/app_config.rs"]
mod tests;
