//! The `agent.json` of the user and of one tab's project, shared by every page
//! of that tab: the documents, their revisions and trust, and saving. Every
//! request names the scope from the tab's own project, which never changes,
//! so a save can never land on the project selected meanwhile.

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, SharedString, Subscription, Task};
use nerve_client::contracts::{
    AgentConfigurationChangedNoticeScope, ConfigurationResourceKind, ConfigurationReviewTarget,
    TrustState,
};
use serde_json::{Value, json};

use super::api::{Method, SettingsApi};
use super::item_review::{ItemReview, ItemReviewEvent};
use super::layered::Layer;
use crate::attention::entries::Scope;
use crate::hub::{Hub, HubEvent};
use crate::model::assign;

pub const CONFLICT_MESSAGE: &str = "Configuration conflict. Review and try again.";

pub const HELD_UNSAVED_MESSAGE: &str = "Not saved: your agent settings file waits for your \
     decision. Trust it before changing settings here.";

pub const HELD_UNSHOWN_MESSAGE: &str = "Your agent settings file is not trusted, so it is not in \
     use. The settings in effect can be shown once a project is open.";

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
    /// The user's file is not trusted and there is no project to read the
    /// settings in effect from: nothing to show or write.
    Unshown {
        digest: String,
    },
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

#[derive(Default)]
struct Slot {
    agent: Option<AgentDocument>,
    error: Option<String>,
    generation: u64,
    saving: bool,
    /// The user's file is not in effect: `agent` holds what is instead, and
    /// is not written.
    held: Option<TrustState>,
    /// The review of a file that can have a decision state.
    review: Option<(Entity<ItemReview>, [Subscription; 2])>,
    /// The document version the review was last read for.
    reviewed: Option<(String, Option<TrustState>)>,
}

pub struct AgentDocuments {
    hub: Entity<Hub>,
    api: Rc<dyn SettingsApi>,
    project_id: Option<String>,
    user: Slot,
    project: Slot,
    /// The attention model lists the user's `agent.json` as waiting.
    user_waiting: bool,
    attention_reads: u64,
    _subscriptions: [Subscription; 2],
}

impl AgentDocuments {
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
            _subscriptions: subscriptions,
        };
        this.load_all(cx);
        this.follow_attention(cx);
        this
    }

    pub fn hub(&self) -> &Entity<Hub> {
        &self.hub
    }

    pub fn api(&self) -> Rc<dyn SettingsApi> {
        self.api.clone()
    }

    pub fn project_id(&self) -> Option<&str> {
        self.project_id.as_deref()
    }

    /// The tab's project name; `None` without a project.
    pub fn project_name(&self, cx: &App) -> Option<SharedString> {
        let hub = self.hub.read(cx);
        let project = hub.project(self.project_id()?, cx)?;
        Some(project.name.clone().into())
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
    pub fn scope(&self, layer: Layer) -> Option<Value> {
        match layer {
            Layer::User => Some(json!({ "scope": "user" })),
            Layer::Project => self
                .project_id
                .as_ref()
                .map(|id| json!({ "scope": "project", "projectId": id })),
        }
    }

    pub fn document(&self, layer: Layer) -> Option<&AgentDocument> {
        self.slot(layer).agent.as_ref()
    }

    /// The layer's stored choices as written in the file.
    pub fn overrides(&self, layer: Layer) -> Option<&Value> {
        match self.document(layer)? {
            AgentDocument::Available { overrides, .. } => Some(overrides),
            AgentDocument::Unavailable { .. } | AgentDocument::Unshown { .. } => None,
        }
    }

    /// What applies below the layer.
    pub fn inherited(&self, layer: Layer) -> Option<&Value> {
        match self.document(layer)? {
            AgentDocument::Available { inherited, .. } => Some(inherited),
            AgentDocument::Unavailable { .. } | AgentDocument::Unshown { .. } => None,
        }
    }

    /// The project's settings file is not trusted: its column is locked.
    pub fn locked(&self) -> bool {
        matches!(
            self.project.agent,
            Some(AgentDocument::Available {
                trust: Some(TrustState::NeedsReview | TrustState::Declined),
                ..
            })
        )
    }

    /// The decision state of the layer's file, when it has one to show.
    pub fn trust(&self, layer: Layer, cx: &App) -> Option<TrustState> {
        match layer {
            Layer::User => user_file_trust(
                self.user_waiting,
                self.review(layer).and_then(|r| r.read(cx).state()),
            ),
            Layer::Project => match self.project.agent {
                Some(AgentDocument::Available { trust, .. }) => trust,
                _ => None,
            },
        }
    }

    pub fn review(&self, layer: Layer) -> Option<&Entity<ItemReview>> {
        self.slot(layer).review.as_ref().map(|(review, _)| review)
    }

    pub fn saving(&self, layer: Layer) -> bool {
        self.slot(layer).saving
    }

    /// The user's file is not trusted: the User values are read-only.
    pub fn user_locked(&self) -> bool {
        self.user.held.is_some()
    }

    /// The layer's load or save problem.
    pub fn error(&self, layer: Layer) -> Option<&str> {
        self.slot(layer).error.as_deref()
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

    fn on_event(&mut self, event: &HubEvent, cx: &mut Context<Self>) {
        match event {
            HubEvent::Connected => self.load_all(cx),
            HubEvent::AgentConfigurationChanged(notice) => match &notice.scope {
                AgentConfigurationChangedNoticeScope::User => self.load_all(cx),
                AgentConfigurationChangedNoticeScope::Project { project_id }
                    if Some(project_id.as_str()) == self.project_id() =>
                {
                    self.load(Layer::Project, cx).detach();
                }
                _ => {}
            },
            // The decision may not change the document's digest.
            HubEvent::WorkbenchNotice { event_type, .. }
                if event_type == "configuration.decided" =>
            {
                self.load_all(cx)
            }
            _ => {}
        }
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
        if assign(&mut self.attention_reads, reads)
            && let Some(review) = self.review(Layer::User)
        {
            review.update(cx, |review, cx| review.load(cx));
        }
    }

    fn load_all(&mut self, cx: &mut Context<Self>) {
        for layer in [Layer::User, Layer::Project] {
            self.load(layer, cx).detach();
        }
    }

    /// Reads a layer's document; a project layer without a project is done.
    pub fn load(&mut self, layer: Layer, cx: &mut Context<Self>) -> Task<()> {
        let Some(scope) = self.scope(layer) else {
            return Task::ready(());
        };
        let slot = self.slot_mut(layer);
        slot.generation += 1;
        let generation = slot.generation;
        let api = self.api.clone();
        let reply = api.call(Method::AgentGet, json!({ "scope": scope }));
        // Where the settings in effect are read while the user's file is held.
        let project = self.project_id.clone().or_else(|| {
            let index = self.hub.read(cx).index.read(cx);
            index.projects().first().map(|p| p.id.to_string())
        });
        let target = (layer == Layer::User)
            .then(|| self.review_target(layer))
            .flatten();
        cx.spawn(async move |this, cx| {
            let result = match reply.await {
                Ok(value) => {
                    let document = parse_agent(&value);
                    match target {
                        Some(target) => in_effect(api, document, target, project).await,
                        None => Ok((document, None)),
                    }
                }
                Err(e) => Err(e),
            };
            let _ = this.update(cx, |this, cx| {
                let slot = this.slot_mut(layer);
                if slot.generation != generation {
                    return;
                }
                match result {
                    Ok((document, held)) => {
                        slot.error = match document {
                            AgentDocument::Unavailable { .. } => Some(
                                "Scoped configuration unavailable. Repair the document, then \
                                 reload."
                                    .to_string(),
                            ),
                            AgentDocument::Unshown { .. } => Some(HELD_UNSHOWN_MESSAGE.into()),
                            AgentDocument::Available { .. } => None,
                        };
                        slot.agent = Some(document);
                        slot.held = held;
                        this.sync_review(layer, cx);
                    }
                    Err(e) => {
                        slot.agent = None;
                        slot.error = Some(e);
                    }
                }
                cx.notify();
            });
        })
    }

    /// Follows the document with the review of a file that can have a
    /// decision state: the project's once per version of the file, the
    /// user's (whose document names no state) every time it may have changed.
    fn sync_review(&mut self, layer: Layer, cx: &mut Context<Self>) {
        let (digest, trust) = match &self.slot(layer).agent {
            Some(AgentDocument::Available { digest, trust, .. }) => (digest, *trust),
            Some(AgentDocument::Unshown { digest }) => (digest, None),
            _ => return,
        };
        if digest == "missing" || (layer == Layer::Project && trust.is_none()) {
            let slot = self.slot_mut(layer);
            slot.review = None;
            slot.reviewed = None;
            return;
        }
        let key = Some((digest.clone(), trust));
        if let Some(review) = self.review(layer) {
            if layer == Layer::User || self.slot(layer).reviewed != key {
                review.update(cx, |review, cx| review.load(cx));
            }
        } else if let Some(target) = self.review_target(layer) {
            let (hub, api) = (self.hub.clone(), self.api.clone());
            let review = cx.new(|cx| ItemReview::new(hub, api, target, cx));
            let subscriptions = [
                cx.observe(&review, move |this, review, cx| {
                    // The bell or another window may learn of a decision
                    // before the document changes.
                    if let Some(state) = review.read(cx).state()
                        && layer == Layer::User
                        && this.user.held != (state != TrustState::Trusted).then_some(state)
                    {
                        this.load(layer, cx).detach();
                    }
                    cx.notify()
                }),
                cx.subscribe(&review, move |this, _, _: &ItemReviewEvent, cx| {
                    this.load(layer, cx).detach()
                }),
            ];
            self.slot_mut(layer).review = Some((review, subscriptions));
        }
        self.slot_mut(layer).reviewed = key;
    }

    /// Declines a waiting file, or revokes a trusted one.
    pub fn decline(&mut self, layer: Layer, cx: &mut Context<Self>) {
        if let Some(review) = self.review(layer) {
            review.update(cx, |review, cx| review.decline(cx));
        }
    }

    pub fn open_review(&self, layer: Layer, cx: &mut Context<Self>) {
        if let Some(target) = self.review_target(layer) {
            self.hub
                .update(cx, |hub, cx| hub.open_review(vec![target], 0, cx));
        }
    }

    /// Saves a layer's changes and resets (pointers below `/overrides`)
    /// against the version on screen, then reads it again. Resolves to
    /// whether it was saved; refused while the layer is being saved.
    pub fn save(
        &mut self,
        layer: Layer,
        changes: Value,
        resets: Vec<String>,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        if self.saving(layer) || self.scope(layer).is_none() {
            return Task::ready(false);
        }
        self.set_saving(layer, true, cx);
        let write = self.write(layer, changes, resets, cx);
        cx.spawn(async move |this, cx| {
            let saved = write.await;
            let _ = this.update(cx, |this, cx| this.set_saving(layer, false, cx));
            saved
        })
    }

    /// Marks a layer as being saved, for a caller that saves several documents
    /// with [`Self::write`].
    pub(super) fn set_saving(&mut self, layer: Layer, saving: bool, cx: &mut Context<Self>) {
        self.slot_mut(layer).saving = saving;
        cx.notify();
    }

    pub(super) fn write(
        &mut self,
        layer: Layer,
        changes: Value,
        resets: Vec<String>,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        if layer == Layer::User && self.user_locked() {
            self.slot_mut(layer).error = Some(HELD_UNSAVED_MESSAGE.into());
            cx.notify();
            return Task::ready(false);
        }
        let Some(AgentDocument::Available {
            revision, digest, ..
        }) = self.document(layer)
        else {
            return Task::ready(false);
        };
        let Some(scope) = self.scope(layer) else {
            return Task::ready(false);
        };
        let reply = self.api.call(
            Method::AgentSave,
            json!({
                "scope": scope,
                "expectedRevision": revision,
                "expectedDigest": digest,
                "changes": changes,
                "resets": resets,
            }),
        );
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let Ok(reload) = this.update(cx, |this, cx| this.load(layer, cx)) else {
                return false;
            };
            reload.await;
            let error = save_error(result);
            let saved = error.is_none();
            let _ = this.update(cx, |this, cx| {
                if let Some(error) = error {
                    this.slot_mut(layer).error = Some(error);
                    cx.notify();
                }
            });
            saved
        })
    }

    /// Republishes a layer's file from disk and reads it again
    /// (`agentConfiguration.reload`).
    pub fn reload(&mut self, layer: Layer, cx: &mut Context<Self>) {
        let Some(scope) = self.scope(layer) else {
            return;
        };
        let reply = self.api.call(
            Method::AgentReload,
            json!({ "target": { "document": "agent", "scope": scope } }),
        );
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(_) => this.load(layer, cx).detach(),
                Err(e) => {
                    this.slot_mut(layer).error = Some(e);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

fn parse_agent(value: &Value) -> AgentDocument {
    if value["status"] != "available" {
        return AgentDocument::Unavailable {
            codes: value["diagnostics"]
                .as_array()
                .into_iter()
                .flatten()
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

/// What applies instead of the user's `document`. While its file waits or was
/// declined, `agentConfiguration.get` returns the file on disk, but the daemon
/// uses the last trusted one: a project's inherited settings show it.
async fn in_effect(
    api: Rc<dyn SettingsApi>,
    document: AgentDocument,
    target: ConfigurationReviewTarget,
    project: Option<String>,
) -> Result<(AgentDocument, Option<TrustState>), String> {
    let AgentDocument::Available {
        revision,
        digest,
        inherited,
        ..
    } = &document
    else {
        return Ok((document, None));
    };
    if digest == "missing" {
        return Ok((document, None));
    }
    let target = serde_json::to_value(target).map_err(|e| e.to_string())?;
    let review = api.call(Method::Review, target).await?;
    let state: TrustState =
        serde_json::from_value(review["state"].clone()).map_err(|e| e.to_string())?;
    if state == TrustState::Trusted {
        return Ok((document, None));
    }
    let settings = match project {
        Some(id) => {
            let scope = json!({ "scope": { "scope": "project", "projectId": id } });
            match parse_agent(&api.call(Method::AgentGet, scope).await?) {
                AgentDocument::Available { inherited, .. } => Some(inherited),
                _ => None,
            }
        }
        None => None,
    };
    let shown = match settings {
        Some(overrides) => AgentDocument::Available {
            revision: *revision,
            digest: digest.clone(),
            trust: None,
            overrides,
            inherited: inherited.clone(),
        },
        None => AgentDocument::Unshown {
            digest: digest.clone(),
        },
    };
    Ok((shown, Some(state)))
}

fn save_error(result: Result<Value, String>) -> Option<String> {
    let value = match result {
        Ok(value) => value,
        Err(e) => return Some(e),
    };
    match value["status"].as_str().unwrap_or("refused") {
        "saved" => None,
        "conflict" => Some(CONFLICT_MESSAGE.to_string()),
        status => Some(format!(
            "Configuration {status}. Reload and review your changes before trying again."
        )),
    }
}

#[cfg(test)]
#[path = "tests/documents.rs"]
mod tests;
