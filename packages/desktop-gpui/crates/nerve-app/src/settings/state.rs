//! The agent settings one Settings tab edits: `agent.json` and the
//! conversation defaults of the user and of the tab's project, the review of
//! an untrusted file, and the catalogs the selects list. Every request names
//! the scope from the tab's own project, which never changes, so a save can
//! never land on the project selected meanwhile.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{Context, Entity, Subscription, Task};
use nerve_client::contracts::{
    AgentConfigurationChangedNoticeScope, ConfigurationResourceKind, ConfigurationReviewTarget,
    ModelInfo, TrustState,
};
use serde_json::{Value, json};

use super::api::{Method, SettingsApi};
use super::general::{self, Page, ProjectValues, Stored, Values, Write};
use super::layered::Layer;
use crate::attention::entries::Scope;
use crate::composer::settings::{ModelRef, ThinkingLevel};
use crate::composer::state::usable_models;
use crate::hub::{Hub, HubEvent};
use crate::model::assign;

pub const STALE_REVIEW_NOTICE: &str =
    "It changed while you were reviewing it. Review it again before you decide.";
pub const CONFLICT_MESSAGE: &str = "Configuration conflict. Review and try again.";

/// `agentConfiguration.get`.
#[derive(Clone, Debug)]
pub enum AgentDocument {
    Available {
        revision: u64,
        digest: String,
        /// Only project files carry one.
        trust: Option<TrustState>,
        overrides: Value,
        inherited: Value,
    },
    Unavailable {
        codes: Vec<String>,
    },
}

/// `conversationDefaults.get`.
#[derive(Clone, Debug)]
pub struct Preferences {
    revision: u64,
    digest: String,
    overrides: Option<String>,
    inherited: Option<String>,
    effective: Option<String>,
}

/// The trust state the user's own file is shown with: its review's, and
/// until that arrives, waiting when the attention model lists it. A trusted
/// file needs no notice. (`agentConfiguration.get` carries a state for
/// project files only.)
pub fn user_file_trust(waiting: bool, reviewed: Option<TrustState>) -> Option<TrustState> {
    match reviewed {
        Some(TrustState::Trusted) => None,
        Some(state) => Some(state),
        None => waiting.then_some(TrustState::NeedsReview),
    }
}

/// The review of an untrusted or trusted settings file.
#[derive(Clone, Debug, Default)]
pub struct Review {
    /// The document digest and state it was read for.
    key: (String, Option<TrustState>),
    /// The digest a decision here acts on.
    digest: Option<String>,
    /// The file's trust state, as reviewed.
    state: Option<TrustState>,
    /// Bumped per read and decision; late answers are dropped.
    generation: u64,
    pub changed_since_decision: bool,
    pub busy: bool,
    pub error: Option<String>,
    pub notice: Option<String>,
}

#[derive(Default)]
struct Slot {
    agent: Option<AgentDocument>,
    agent_error: Option<String>,
    agent_generation: u64,
    preferences: Option<Preferences>,
    preferences_error: Option<String>,
    /// The defaults document cannot be read: Reload is offered.
    preferences_unavailable: bool,
    preferences_generation: u64,
    saving_agent: bool,
    saving_preferences: bool,
    review: Review,
}

pub struct RuleSetOption {
    pub id: String,
    pub name: String,
}

pub struct GeneralState {
    hub: Entity<Hub>,
    api: Rc<dyn SettingsApi>,
    project_id: Option<String>,
    user: Slot,
    project: Slot,
    /// The attention model lists the user's `agent.json` as waiting.
    user_waiting: bool,
    attention_reads: u64,
    models: Vec<ModelInfo>,
    configured_providers: Option<HashSet<String>>,
    pub rule_sets: Vec<RuleSetOption>,
    /// (name, label) of the profiles a main agent can use.
    pub profiles: Vec<(String, String)>,
    _subscriptions: [Subscription; 2],
}

impl GeneralState {
    pub fn new(
        hub: Entity<Hub>,
        api: Rc<dyn SettingsApi>,
        project_id: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let attention = hub.read(cx).attention.clone();
        let subscriptions = [
            cx.subscribe(&hub, |this, _, event, cx| this.on_event(event, cx)),
            cx.observe(&attention, |this, _, cx| this.follow_attention(cx)),
        ];
        let mut this = Self {
            hub,
            api,
            project_id,
            user: Slot::default(),
            project: Slot::default(),
            user_waiting: false,
            attention_reads: 0,
            models: Vec::new(),
            configured_providers: None,
            rule_sets: Vec::new(),
            profiles: Vec::new(),
            _subscriptions: subscriptions,
        };
        this.load_documents(cx);
        this.load_catalogs(cx);
        this.follow_attention(cx);
        this
    }

    /// The bell's model says whether the user's file waits; each of its reads
    /// may follow a change on disk, so the review is read again.
    fn follow_attention(&mut self, cx: &mut Context<Self>) {
        let attention = self.hub.read(cx).attention.read(cx);
        let waiting = attention.entries().iter().any(|e| {
            e.kind == ConfigurationResourceKind::AgentPreferences && e.scope == Scope::User
        });
        let reads = attention.reads();
        if assign(&mut self.user_waiting, waiting) {
            cx.notify();
        }
        if assign(&mut self.attention_reads, reads) {
            self.load_review(Layer::User, cx);
        }
    }

    /// The trust state of the user's `agent.json`, when it is to be shown.
    pub fn user_trust(&self) -> Option<TrustState> {
        user_file_trust(self.user_waiting, self.user.review.state)
    }

    pub fn project_id(&self) -> Option<&str> {
        self.project_id.as_deref()
    }

    fn on_event(&mut self, event: &HubEvent, cx: &mut Context<Self>) {
        match event {
            HubEvent::Connected => {
                self.load_documents(cx);
                self.load_catalogs(cx);
            }
            HubEvent::WorkbenchConnected => self.load_catalogs(cx),
            HubEvent::AgentConfigurationChanged(notice) => match &notice.scope {
                AgentConfigurationChangedNoticeScope::User => {
                    self.load_agent(Layer::User, cx).detach();
                    self.load_agent(Layer::Project, cx).detach();
                }
                AgentConfigurationChangedNoticeScope::Project { project_id }
                    if Some(project_id.as_str()) == self.project_id() =>
                {
                    self.load_agent(Layer::Project, cx).detach();
                }
                _ => {}
            },
            HubEvent::ConversationDefaultsChanged => {
                self.load_preferences(Layer::User, cx).detach();
                self.load_preferences(Layer::Project, cx).detach();
            }
            HubEvent::WorkbenchNotice { event_type, .. } => {
                if event_type == "configuration.decided" {
                    // The decision may not change the document's digest.
                    for review in [&mut self.user.review, &mut self.project.review] {
                        review.key = Default::default();
                        review.notice = None;
                        review.error = None;
                    }
                    self.load_documents(cx);
                    self.load_catalogs(cx);
                } else if event_type.starts_with("agentProfiles.") {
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

    /// The layer's scope; `None` for the project without one.
    fn scope(&self, layer: Layer) -> Option<Value> {
        match layer {
            Layer::User => Some(json!({ "scope": "user" })),
            Layer::Project => self
                .project_id
                .as_ref()
                .map(|id| json!({ "scope": "project", "projectId": id })),
        }
    }

    pub fn review_target(&self, layer: Layer) -> Option<ConfigurationReviewTarget> {
        let mut target = json!({
            "kind": "agent-preferences",
            "scope": "user",
            "id": "agent.json",
        });
        if layer == Layer::Project {
            target["scope"] = "project".into();
            target["projectId"] = self.project_id.clone()?.into();
        }
        serde_json::from_value(target).ok()
    }

    fn load_documents(&mut self, cx: &mut Context<Self>) {
        for layer in [Layer::User, Layer::Project] {
            self.load_agent(layer, cx).detach();
            self.load_preferences(layer, cx).detach();
        }
    }

    fn load_agent(&mut self, layer: Layer, cx: &mut Context<Self>) -> Task<()> {
        let Some(scope) = self.scope(layer) else {
            return Task::ready(());
        };
        let slot = self.slot_mut(layer);
        slot.agent_generation += 1;
        let generation = slot.agent_generation;
        let reply = self.api.call(Method::AgentGet, json!({ "scope": scope }));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                let slot = this.slot_mut(layer);
                if slot.agent_generation != generation {
                    return;
                }
                match result {
                    Ok(value) => {
                        let document = parse_agent(&value);
                        slot.agent_error = matches!(document, AgentDocument::Unavailable { .. })
                            .then(|| {
                                "Scoped configuration unavailable. Repair the document, then \
                                 reload."
                                    .to_string()
                            });
                        slot.agent = Some(document);
                        this.load_review(layer, cx);
                    }
                    Err(e) => {
                        slot.agent = None;
                        slot.agent_error = Some(e);
                    }
                }
                cx.notify();
            });
        })
    }

    fn load_preferences(&mut self, layer: Layer, cx: &mut Context<Self>) -> Task<()> {
        let Some(scope) = self.scope(layer) else {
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
            .scope(Layer::Project)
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
                        .inspect_err(|e| log::warn!("model.list: {e}"))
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

    pub fn agent_document(&self, layer: Layer) -> Option<&AgentDocument> {
        self.slot(layer).agent.as_ref()
    }

    pub fn review(&self, layer: Layer) -> &Review {
        &self.slot(layer).review
    }

    pub fn saving(&self, layer: Layer, preference: bool) -> bool {
        let slot = self.slot(layer);
        if preference {
            slot.saving_preferences
        } else {
            slot.saving_agent
        }
    }

    pub fn has_preferences(&self, layer: Layer) -> bool {
        self.slot(layer).preferences.is_some()
    }

    pub fn preferences_unavailable(&self, layer: Layer) -> bool {
        self.slot(layer).preferences_unavailable
    }

    pub fn error(&self) -> Option<&str> {
        [
            &self.user.agent_error,
            &self.user.preferences_error,
            &self.project.agent_error,
            &self.project.preferences_error,
        ]
        .into_iter()
        .find_map(|e| e.as_deref())
    }

    /// The page's values once both layers are read, and whether a layer
    /// chose a reasoning level its model does not support.
    pub fn page(&self) -> Option<(Page, bool)> {
        let Some(AgentDocument::Available {
            overrides,
            inherited,
            ..
        }) = &self.user.agent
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
        let project = if self.project_id.is_some() {
            let Some(AgentDocument::Available {
                overrides: project,
                inherited,
                trust,
                ..
            }) = &self.project.agent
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
    pub fn project_override_count(&self) -> usize {
        let Some(AgentDocument::Available {
            overrides,
            inherited,
            ..
        }) = &self.project.agent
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
            .any(|w| self.saving(w.layer, w.preference) || self.scope(w.layer).is_none())
        {
            return;
        }
        for write in &writes {
            self.set_saving(write.layer, write.preference, true);
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut failed = false;
            for write in writes {
                if !failed {
                    let sent = this.update(cx, |this, _| this.send(&write)).ok().flatten();
                    if let Some(reply) = sent {
                        let result = reply.await;
                        let Ok(reload) = this.update(cx, |this, cx| {
                            if write.preference {
                                this.load_preferences(write.layer, cx)
                            } else {
                                this.load_agent(write.layer, cx)
                            }
                        }) else {
                            return;
                        };
                        reload.await;
                        let error = save_error(result, write.preference);
                        failed = error.is_some();
                        let _ = this.update(cx, |this, cx| {
                            if let Some(error) = error {
                                let slot = this.slot_mut(write.layer);
                                if write.preference {
                                    slot.preferences_error = Some(error);
                                } else {
                                    slot.agent_error = Some(error);
                                }
                                cx.notify();
                            }
                        });
                    }
                }
                let _ = this.update(cx, |this, cx| {
                    this.set_saving(write.layer, write.preference, false);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn set_saving(&mut self, layer: Layer, preference: bool, saving: bool) {
        let slot = self.slot_mut(layer);
        if preference {
            slot.saving_preferences = saving;
        } else {
            slot.saving_agent = saving;
        }
    }

    /// Sends one write; `None` when its document was never read.
    fn send(&self, write: &Write) -> Option<super::api::Reply> {
        let slot = self.slot(write.layer);
        let (revision, digest) = if write.preference {
            let p = slot.preferences.as_ref()?;
            (p.revision, p.digest.clone())
        } else {
            let Some(AgentDocument::Available {
                revision, digest, ..
            }) = &slot.agent
            else {
                return None;
            };
            (*revision, digest.clone())
        };
        let method = if write.preference {
            Method::DefaultsSave
        } else {
            Method::AgentSave
        };
        Some(self.api.call(
            method,
            json!({
                "scope": self.scope(write.layer)?,
                "expectedRevision": revision,
                "expectedDigest": digest,
                "changes": write.changes,
                "resets": write.resets,
            }),
        ))
    }

    /// Reads a document again from disk (`agentConfiguration.reload`).
    pub fn reload(&mut self, layer: Layer, preference: bool, cx: &mut Context<Self>) {
        let Some(scope) = self.scope(layer) else {
            return;
        };
        let document = if preference {
            "conversation-defaults"
        } else {
            "agent"
        };
        let reply = self.api.call(
            Method::AgentReload,
            json!({ "target": { "document": document, "scope": scope } }),
        );
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(e) = result {
                    let slot = this.slot_mut(layer);
                    if preference {
                        slot.preferences_error = Some(e);
                    } else {
                        slot.agent_error = Some(e);
                    }
                    cx.notify();
                } else if preference {
                    this.load_preferences(layer, cx).detach();
                } else {
                    this.load_agent(layer, cx).detach();
                }
            });
        })
        .detach();
    }

    /// Reads the review of a file that can have a decision state: the
    /// project's once per version of the file, the user's (whose document
    /// names no state) every time it may have changed.
    fn load_review(&mut self, layer: Layer, cx: &mut Context<Self>) {
        let Some(AgentDocument::Available { digest, trust, .. }) = &self.slot(layer).agent else {
            return;
        };
        if digest == "missing" || (layer == Layer::Project && trust.is_none()) {
            self.slot_mut(layer).review = Review::default();
            return;
        }
        let key = (digest.clone(), *trust);
        if layer == Layer::Project && self.slot(layer).review.key == key {
            return;
        }
        let Some(target) = self.review_target(layer) else {
            return;
        };
        let review = &mut self.slot_mut(layer).review;
        review.key = key;
        review.generation += 1;
        let generation = review.generation;
        let reply = self.api.call(Method::Review, json!(target));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                let review = &mut this.slot_mut(layer).review;
                if review.generation != generation {
                    return;
                }
                match result {
                    Ok(value) => {
                        // A problem belongs to the content it was about.
                        if review.digest.as_deref() != value["digest"].as_str() {
                            review.notice = None;
                            review.error = None;
                        }
                        review.read(&value);
                    }
                    Err(e) => review.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Declines a waiting file, or revokes a trusted one, on the digest that
    /// was read.
    pub fn decline(&mut self, layer: Layer, cx: &mut Context<Self>) {
        let Some(target) = self.review_target(layer) else {
            return;
        };
        let review = &mut self.slot_mut(layer).review;
        let Some(digest) = review.digest.clone().filter(|_| !review.busy) else {
            return;
        };
        review.busy = true;
        review.generation += 1;
        review.error = None;
        review.notice = None;
        cx.notify();
        let decide = self.api.call(
            Method::Decide,
            json!({ "target": target, "digest": digest, "trusted": false }),
        );
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match decide.await {
                Ok(value) => Ok((value, false)),
                // A refusal is usually a stale digest: show the current
                // content instead.
                Err(error) => match api.call(Method::Review, json!(target)).await {
                    Ok(current) if current["digest"].as_str() != Some(&digest) => {
                        Ok((current, true))
                    }
                    _ => Err(error),
                },
            };
            let _ = this.update(cx, |this, cx| {
                let review = &mut this.slot_mut(layer).review;
                review.busy = false;
                match outcome {
                    Ok((value, stale)) => {
                        review.read(&value);
                        review.notice = stale.then(|| STALE_REVIEW_NOTICE.to_string());
                    }
                    Err(e) => review.error = Some(e),
                }
                this.load_agent(layer, cx).detach();
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_review(&self, layer: Layer, cx: &mut Context<Self>) {
        if let Some(target) = self.review_target(layer) {
            self.hub
                .update(cx, |hub, cx| hub.open_review(vec![target], 0, cx));
        }
    }
}

impl Review {
    fn read(&mut self, detail: &Value) {
        self.digest = detail["digest"].as_str().map(str::to_string);
        self.state = serde_json::from_value(detail["state"].clone()).ok();
        self.changed_since_decision = detail["changedSinceDecision"] == true;
    }
}

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn parse_agent(value: &Value) -> AgentDocument {
    if value["status"] != "available" {
        return AgentDocument::Unavailable {
            codes: items(&value["diagnostics"])
                .filter_map(|d| d["code"].as_str().map(str::to_string))
                .collect(),
        };
    }
    let source = &value["source"];
    AgentDocument::Available {
        revision: source["revision"].as_u64().unwrap_or(0),
        digest: source["digest"].as_str().unwrap_or("missing").to_string(),
        trust: serde_json::from_value(value["trustState"].clone()).ok(),
        overrides: value["overrides"].clone(),
        inherited: value["inherited"].clone(),
    }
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

fn save_error(result: Result<Value, String>, preference: bool) -> Option<String> {
    let value = match result {
        Ok(value) => value,
        Err(e) => return Some(e),
    };
    let status = value["status"].as_str().unwrap_or("refused");
    match status {
        "saved" => None,
        _ if preference => Some(format!(
            "Creation preferences {status}. Refresh and try again."
        )),
        "conflict" => Some(CONFLICT_MESSAGE.to_string()),
        _ => Some(format!(
            "Configuration {status}. Reload and review your changes before trying again."
        )),
    }
}

/// Profiles a main agent can use (`lead` or `both`), trusted and applicable.
fn lead_profiles(value: &Value) -> Vec<(String, String)> {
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
