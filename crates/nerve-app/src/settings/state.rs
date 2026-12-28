//! What General edits: the shared `agent.json` documents of the tab
//! (`documents`), the conversation defaults of the user and of the tab's
//! project, and the catalogs the selects list.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{App, Context, Entity, Subscription, Task};
use nerve_client::contracts::{ModelInfo, TrustState};
use serde_json::{Value, json};

use super::api::{Method, SettingsApi};
use super::documents::{AgentDocument, AgentDocuments};
use super::general::{self, Page, ProjectValues, Stored, Values, Write};
use super::layered::Layer;
use crate::composer::settings::{ModelRef, ThinkingLevel};
use crate::composer::state::usable_models;
use crate::hub::HubEvent;

/// `conversationDefaults.get`.
#[derive(Clone, Debug)]
pub struct Preferences {
    revision: u64,
    digest: String,
    overrides: Option<String>,
    inherited: Option<String>,
    effective: Option<String>,
}

#[derive(Default)]
struct Slot {
    preferences: Option<Preferences>,
    preferences_error: Option<String>,
    /// The defaults document cannot be read: Reload is offered.
    preferences_unavailable: bool,
    preferences_generation: u64,
    saving_preferences: bool,
}

pub struct RuleSetOption {
    pub id: String,
    pub name: String,
}

pub struct GeneralState {
    api: Rc<dyn SettingsApi>,
    documents: Entity<AgentDocuments>,
    user: Slot,
    project: Slot,
    models: Vec<ModelInfo>,
    configured_providers: Option<HashSet<String>>,
    pub rule_sets: Vec<RuleSetOption>,
    /// (name, label) of the profiles a main agent can use.
    pub profiles: Vec<(String, String)>,
    _subscriptions: [Subscription; 2],
}

impl GeneralState {
    pub fn new(documents: Entity<AgentDocuments>, cx: &mut Context<Self>) -> Self {
        let (hub, api) = {
            let documents = documents.read(cx);
            (documents.hub().clone(), documents.api())
        };
        let subscriptions = [
            cx.subscribe(&hub, |this, _, event, cx| this.on_event(event, cx)),
            cx.observe(&documents, |_, _, cx| cx.notify()),
        ];
        let mut this = Self {
            api,
            documents,
            user: Slot::default(),
            project: Slot::default(),
            models: Vec::new(),
            configured_providers: None,
            rule_sets: Vec::new(),
            profiles: Vec::new(),
            _subscriptions: subscriptions,
        };
        this.load_all_preferences(cx);
        this.load_catalogs(cx);
        this
    }

    pub fn documents(&self) -> &Entity<AgentDocuments> {
        &self.documents
    }

    fn load_all_preferences(&mut self, cx: &mut Context<Self>) {
        for layer in [Layer::User, Layer::Project] {
            self.load_preferences(layer, cx).detach();
        }
    }

    fn on_event(&mut self, event: &HubEvent, cx: &mut Context<Self>) {
        match event {
            HubEvent::Connected => {
                self.load_all_preferences(cx);
                self.load_catalogs(cx);
            }
            HubEvent::WorkbenchConnected => self.load_catalogs(cx),
            HubEvent::ConversationDefaultsChanged => self.load_all_preferences(cx),
            HubEvent::WorkbenchNotice { event_type, .. } => {
                if event_type == "configuration.decided" {
                    self.load_all_preferences(cx);
                    self.load_catalogs(cx);
                } else if event_type.starts_with("agentProfiles.")
                    || matches!(
                        event_type.as_str(),
                        "providers.catalog_changed" | "auth.providers_changed"
                    )
                {
                    self.load_catalogs(cx);
                }
            }
            _ => {}
        }
    }

    fn slot(&self, layer: Layer) -> &Slot {
        match layer {
            Layer::User => &self.user,
            Layer::Project => &self.project,
        }
    }

    fn slot_mut(&mut self, layer: Layer) -> &mut Slot {
        match layer {
            Layer::User => &mut self.user,
            Layer::Project => &mut self.project,
        }
    }

    fn scope(&self, layer: Layer, cx: &App) -> Option<Value> {
        self.documents.read(cx).scope(layer)
    }

    fn load_preferences(&mut self, layer: Layer, cx: &mut Context<Self>) -> Task<()> {
        let Some(scope) = self.scope(layer, cx) else {
            return Task::ready(());
        };
        let slot = self.slot_mut(layer);
        slot.preferences_generation += 1;
        let generation = slot.preferences_generation;
        let reply = self
            .api
            .call(Method::DefaultsGet, json!({ "scope": scope }));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                let slot = this.slot_mut(layer);
                if slot.preferences_generation != generation {
                    return;
                }
                match result {
                    Ok(value) => {
                        slot.preferences = parse_preferences(&value);
                        slot.preferences_unavailable = slot.preferences.is_none();
                        slot.preferences_error = slot
                            .preferences_unavailable
                            .then(|| "Creation preferences unavailable.".to_string());
                    }
                    Err(e) => {
                        slot.preferences = None;
                        slot.preferences_unavailable = false;
                        slot.preferences_error = Some(e);
                    }
                }
                cx.notify();
            });
        })
    }

    fn load_catalogs(&mut self, cx: &mut Context<Self>) {
        let scope = self
            .scope(Layer::Project, cx)
            .unwrap_or_else(|| json!({ "scope": "user" }));
        let models = self.api.call(Method::ModelList, json!({}));
        let providers = self.api.call(Method::ProvidersList, json!({}));
        let rule_sets = self.api.call(Method::RuleSetList, json!({}));
        let profiles = self
            .api
            .call(Method::ProfilesList, json!({ "scope": scope }));
        cx.spawn(async move |this, cx| {
            let (models, providers) = (models.await, providers.await);
            let (rule_sets, profiles) = (rule_sets.await, profiles.await);
            let _ = this.update(cx, |this, cx| {
                if let Ok(value) = models {
                    this.models = serde_json::from_value(value["models"].clone())
                        .inspect_err(|e| tracing::warn!("model.list: {e}"))
                        .unwrap_or_default();
                }
                if let Ok(value) = providers {
                    this.configured_providers = Some(
                        items(&value["providers"])
                            .filter(|p| p["configured"] == true)
                            .filter_map(|p| p["provider"].as_str().map(str::to_string))
                            .collect(),
                    );
                }
                if let Ok(value) = rule_sets {
                    this.rule_sets = items(&value["ruleSets"])
                        .filter(|r| r["id"] != "baseline" && r["enabled"] == true)
                        .filter_map(|r| {
                            Some(RuleSetOption {
                                id: r["id"].as_str()?.to_string(),
                                name: r["name"].as_str()?.to_string(),
                            })
                        })
                        .collect();
                }
                if let Ok(value) = profiles {
                    this.profiles = lead_profiles(&value["profiles"]);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The models of configured providers, as the web offers them in
    /// settings (no test models).
    pub fn models(&self) -> Vec<&ModelInfo> {
        usable_models(&self.models, self.configured_providers.as_ref(), &[])
            .into_iter()
            .filter(|m| m.faux != Some(true))
            .collect()
    }

    pub fn model_info(&self, model: &ModelRef) -> Option<&ModelInfo> {
        self.models
            .iter()
            .find(|m| m.provider == model.provider && m.model_id == model.model_id)
    }

    pub fn supported_levels(&self, model: &ModelRef) -> Vec<ThinkingLevel> {
        self.model_info(model)
            .map(|m| {
                m.supported_thinking_levels
                    .iter()
                    .filter_map(|l| ThinkingLevel::from_key(&l.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn saving(&self, layer: Layer, preference: bool, cx: &App) -> bool {
        if preference {
            self.slot(layer).saving_preferences
        } else {
            self.documents.read(cx).saving(layer)
        }
    }

    pub fn has_preferences(&self, layer: Layer) -> bool {
        self.slot(layer).preferences.is_some()
    }

    pub fn preferences_unavailable(&self, layer: Layer) -> bool {
        self.slot(layer).preferences_unavailable
    }

    pub fn error<'a>(&'a self, cx: &'a App) -> Option<&'a str> {
        let documents = self.documents.read(cx);
        [
            documents.error(Layer::User),
            self.user.preferences_error.as_deref(),
            documents.error(Layer::Project),
            self.project.preferences_error.as_deref(),
        ]
        .into_iter()
        .flatten()
        .next()
    }

    /// The page's values once both layers are read, and whether a layer
    /// chose a reasoning level its model does not support.
    pub fn page(&self, cx: &App) -> Option<(Page, bool)> {
        let documents = self.documents.read(cx);
        let Some(AgentDocument::Available {
            overrides,
            inherited,
            ..
        }) = documents.document(Layer::User)
        else {
            return None;
        };
        let preferences = self.user.preferences.as_ref();
        let user_settings = general::merge(inherited, overrides);
        let effective_profile = preferences.and_then(|p| p.effective.as_deref());
        let mut user = Values::new(&user_settings, effective_profile);
        let mut conflict = self.fit(&mut user, &[overrides]);
        let defaults = Values::new(inherited, preferences.and_then(|p| p.inherited.as_deref()));
        let user_stored = Stored {
            overrides: general::normalize(overrides, inherited),
            start_profile: own_profile(preferences),
        };
        let project = if documents.project_id().is_some() {
            let Some(AgentDocument::Available {
                overrides: project,
                inherited,
                trust,
                ..
            }) = documents.document(Layer::Project)
            else {
                return None;
            };
            let preferences = self.project.preferences.as_ref();
            let locked = trust.is_some_and(|t| t != TrustState::Trusted);
            let values = if locked {
                user.clone()
            } else {
                let mut values = Values::new(
                    &general::merge(&user_settings, project),
                    preferences
                        .and_then(|p| p.effective.as_deref())
                        .or(effective_profile),
                );
                conflict |= self.fit(&mut values, &[overrides, project]);
                values
            };
            Some(ProjectValues {
                values,
                stored: Stored {
                    overrides: general::normalize(project, inherited),
                    start_profile: own_profile(preferences),
                },
                locked,
            })
        } else {
            None
        };
        let page = Page {
            defaults,
            user,
            user_stored,
            project,
        };
        Some((page, conflict))
    }

    fn fit(&self, values: &mut Values, layers: &[&Value]) -> bool {
        let supported = values
            .model()
            .map(|m| self.supported_levels(&m))
            .unwrap_or_default();
        general::fit_reasoning(values, layers, &supported)
    }

    /// The project's own settings on the General page (the overrides count).
    pub fn project_override_count(&self, cx: &App) -> usize {
        let Some(AgentDocument::Available {
            overrides,
            inherited,
            ..
        }) = self.documents.read(cx).document(Layer::Project)
        else {
            return 0;
        };
        super::project_page_diffs::agent_override_pointers(
            &general::normalize(overrides, inherited),
            super::project_page_diffs::OverridePage::General,
        )
        .len()
    }

    /// Writes the documents a change touches, in order, each against the
    /// version on screen. Nothing happens while one of them is being saved.
    pub fn save(&mut self, writes: Vec<Write>, cx: &mut Context<Self>) {
        if writes
            .iter()
            .any(|w| self.saving(w.layer, w.preference, cx) || self.scope(w.layer, cx).is_none())
        {
            return;
        }
        for write in &writes {
            self.set_saving(write.layer, write.preference, true, cx);
        }
        cx.spawn(async move |this, cx| {
            let mut failed = false;
            for write in writes {
                if !failed {
                    let Ok(task) = this.update(cx, |this, cx| this.send(&write, cx)) else {
                        return;
                    };
                    failed = !task.await;
                }
                let _ = this.update(cx, |this, cx| {
                    this.set_saving(write.layer, write.preference, false, cx)
                });
            }
        })
        .detach();
    }

    fn set_saving(&mut self, layer: Layer, preference: bool, saving: bool, cx: &mut Context<Self>) {
        if preference {
            self.slot_mut(layer).saving_preferences = saving;
            cx.notify();
        } else {
            self.documents
                .update(cx, |documents, cx| documents.set_saving(layer, saving, cx));
        }
    }

    /// Sends one write; resolves to whether it was saved, or to true when its
    /// document was never read.
    fn send(&mut self, write: &Write, cx: &mut Context<Self>) -> Task<bool> {
        let (layer, changes) = (write.layer, write.changes.clone());
        let resets = write.resets.clone();
        if !write.preference {
            return self
                .documents
                .update(cx, |documents, cx| match documents.document(layer) {
                    Some(AgentDocument::Available { .. }) => {
                        documents.write(layer, changes, resets, cx)
                    }
                    _ => Task::ready(true),
                });
        }
        let (Some(p), Some(scope)) = (&self.slot(layer).preferences, self.scope(layer, cx)) else {
            return Task::ready(true);
        };
        let reply = self.api.call(
            Method::DefaultsSave,
            json!({
                "scope": scope,
                "expectedRevision": p.revision,
                "expectedDigest": p.digest,
                "changes": changes,
                "resets": resets,
            }),
        );
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let Ok(reload) = this.update(cx, |this, cx| this.load_preferences(layer, cx)) else {
                return false;
            };
            reload.await;
            let error = save_error(result);
            let saved = error.is_none();
            let _ = this.update(cx, |this, cx| {
                if let Some(error) = error {
                    this.slot_mut(layer).preferences_error = Some(error);
                    cx.notify();
                }
            });
            saved
        })
    }

    /// Reads a layer's conversation defaults again from disk.
    pub fn reload_preferences(&mut self, layer: Layer, cx: &mut Context<Self>) {
        let Some(scope) = self.scope(layer, cx) else {
            return;
        };
        let reply = self.api.call(
            Method::AgentReload,
            json!({ "target": { "document": "conversation-defaults", "scope": scope } }),
        );
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(_) => this.load_preferences(layer, cx).detach(),
                Err(e) => {
                    this.slot_mut(layer).preferences_error = Some(e);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn parse_preferences(value: &Value) -> Option<Preferences> {
    let profile = |key: &str| {
        value[key]["defaultAgentProfile"]
            .as_str()
            .map(str::to_string)
    };
    (value["status"] == "available").then(|| Preferences {
        revision: value["source"]["revision"].as_u64().unwrap_or(0),
        digest: value["source"]["digest"]
            .as_str()
            .unwrap_or("missing")
            .to_string(),
        overrides: profile("overrides"),
        inherited: profile("inherited"),
        effective: profile("effective"),
    })
}

/// The layer's own start profile; one equal to what it inherits chooses
/// nothing.
fn own_profile(preferences: Option<&Preferences>) -> Option<String> {
    let p = preferences?;
    p.overrides
        .clone()
        .filter(|own| Some(own) != p.inherited.as_ref())
}

fn save_error(result: Result<Value, String>) -> Option<String> {
    let value = match result {
        Ok(value) => value,
        Err(e) => return Some(e),
    };
    let status = value["status"].as_str().unwrap_or("refused");
    (status != "saved").then(|| format!("Creation preferences {status}. Refresh and try again."))
}

/// Profiles a main agent can use (`lead` or `both`), trusted and applicable.
pub(super) fn lead_profiles(value: &Value) -> Vec<(String, String)> {
    items(value)
        .filter(|p| {
            p["definition"].is_object()
                && p["trustState"].as_str().unwrap_or("trusted") == "trusted"
                && p["applicable"].as_bool().unwrap_or(true)
                && p["definition"]["usableBy"] != "subagent"
        })
        .filter_map(|p| {
            let name = p["name"].as_str()?;
            let label = p["definition"]["label"].as_str().unwrap_or(name);
            Some((name.to_string(), label.to_string()))
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/state.rs"]
mod tests;
