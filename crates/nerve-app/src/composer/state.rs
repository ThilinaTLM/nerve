//! What the composer shows and edits besides text: model, permission,
//! profile and capability catalogs, the agent configuration of the target
//! (an open conversation or a new-conversation draft), prompt suggestions and
//! token usage. Mirrors the web composer's data flow:
//!
//! - Existing conversation: `agentConfiguration.getEffective` for the resolved
//!   settings, `agentConfiguration.get` for the revision/digest to write with,
//!   `agentConfiguration.save` for changes, `conversation.previewAgentProfile`
//!   + `setAgentProfile` to switch profiles.
//! - Draft: client-side sparse overrides resolved with
//!   `agentConfiguration.resolveProject`; sent with `conversation.create`.

use std::collections::{HashMap, HashSet};

use gpui::{Context, Entity, EventEmitter, Subscription};
use nerve_client::Client;
use nerve_client::contracts::operations::{
    AgentConfigurationGet, AgentConfigurationGetEffective, AgentConfigurationResolveProject,
    AgentConfigurationSave, AgentProfilesList, AuthProvidersList, CompletionSlashList,
    ConversationDefaultsGet, ConversationGetUsage, ConversationPreviewAgentProfile,
    ConversationSetAgentProfile, ModelList, PermissionRuleSetList, PromptSuggestionListForProject,
    SkillList,
};
use nerve_client::contracts::{
    AgentConfigurationChangedNoticeScope, AuthProvidersListParams, CompletionSlashListParams,
    CompletionSlashListResultItemsItem, ConfigurationReviewTarget, ConfigurationReviewTargetKind,
    ConfigurationReviewTargetScope, ConversationGetSnapshotParams, ConversationGetUsageResult,
    ModelInfo, ModelListParams, PermissionRuleSetListParams,
    PermissionRuleSetListResultRuleSetsItem, PromptSuggestionListForProjectParams,
    PromptSuggestionListForProjectResultSuggestionsItem,
    PromptSuggestionListForProjectResultTrustRequestsItem as TrustRequest,
    PromptSuggestionListForProjectResultTrustRequestsItemSourceKind as SourceKind, SkillListParams,
    SkillListResultSkillsItem,
};
use serde_json::{Value, json};

use nerve_ui::components::ModalLayer;

use super::settings::{
    ModelRef, Resolution, ThinkingLevel, escape, override_paths, remove_pointer, set_pointer,
};
use crate::hub::{Hub, HubEvent};
use crate::tabs::DraftId;

pub type Suggestion = PromptSuggestionListForProjectResultSuggestionsItem;
pub type SlashItem = CompletionSlashListResultItemsItem;
pub type RuleSet = PermissionRuleSetListResultRuleSetsItem;
pub type Skill = SkillListResultSkillsItem;
pub type Usage = ConversationGetUsageResult;

/// What the composer configures: an open conversation or a
/// new-conversation draft.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Conversation(String),
    Draft { id: DraftId, project_id: String },
}

/// An agent profile from `agentProfiles.list`.
#[derive(Clone, Debug)]
pub struct Profile {
    pub name: String,
    pub label: String,
    pub digest: String,
    pub source: String,
    pub usable_by_lead: bool,
    pub usable_by_subagent: bool,
    /// Authored launch default for sub-agents.
    pub default_enabled: bool,
    pub needs_review: bool,
    /// When to pick it (`definition.whenToUse`), shown in the pickers.
    pub when_to_use: Option<String>,
    /// Usable as the lead in this scope (sub-agent-only profiles are not).
    pub applicable: bool,
    /// Why it cannot be used, when it cannot.
    pub error: Option<String>,
}

impl Profile {
    fn from_json(entry: &Value) -> Option<Self> {
        let name = entry["name"].as_str()?.to_string();
        let definition = &entry["definition"];
        let trust = entry["trustState"].as_str().unwrap_or("trusted");
        let usable_by = definition["usableBy"].as_str().unwrap_or("both");
        let applicable = entry["applicable"].as_bool().unwrap_or(true);
        let error = (definition.is_null() || trust != "trusted").then(|| {
            let codes: Vec<&str> = entry["diagnostics"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|d| d["code"].as_str())
                .collect();
            if codes.is_empty() {
                "Profile unavailable or untrusted".to_string()
            } else {
                codes.join(", ")
            }
        });
        Some(Self {
            label: definition["label"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| title_case(&name)),
            digest: entry["digest"].as_str().unwrap_or_default().to_string(),
            source: entry["source"].as_str().unwrap_or("builtin").to_string(),
            usable_by_lead: usable_by != "subagent",
            usable_by_subagent: usable_by != "lead",
            default_enabled: definition["enabled"].as_bool().unwrap_or(true),
            needs_review: trust == "needs_review" && applicable,
            when_to_use: definition["whenToUse"].as_str().map(str::to_string),
            applicable,
            error,
            name,
        })
    }
}

fn title_case(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
        .replace('-', " ")
}

/// Per-project creation preferences (`conversationDefaults.get`).
#[derive(Clone, Debug, Default)]
struct ProjectDefaults {
    scoped_models: Vec<ModelRef>,
    /// The profile new conversations start with (`effective.defaultAgentProfile`).
    default_profile: Option<String>,
}

/// The agent configuration the composer shows for one target.
#[derive(Clone, Debug, Default)]
pub struct AgentView {
    pub resolution: Resolution,
    /// The applied profile's name.
    pub profile: Option<String>,
    /// The target's own sparse overrides (what reset removes).
    pub overrides: Value,
    /// Viewing a sub-agent: its configuration is read-only here.
    pub child: bool,
}

struct Draft {
    /// Explicitly chosen profile; `None` uses the project default.
    profile: Option<String>,
    overrides: Value,
    view: Option<AgentView>,
    generation: u64,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            profile: None,
            overrides: json!({}),
            view: None,
            generation: 0,
        }
    }
}

struct ConversationAgent {
    view: AgentView,
    /// Revision and digest of the conversation document, for writes.
    version: Option<(u64, String)>,
}

/// What a draft sends with `conversation.create`.
#[derive(Clone, Debug)]
pub struct DraftLaunch {
    pub overrides: Value,
    pub profile: Option<(String, String)>,
}

pub enum ComposerStateEvent {
    /// A write failed; shown under the composer.
    Error(String),
}

pub struct ComposerState {
    hub: Entity<Hub>,
    models: Vec<ModelInfo>,
    configured_providers: Option<HashSet<String>>,
    pub rule_sets: Vec<RuleSet>,
    pub slash: Vec<SlashItem>,
    skills: HashMap<String, Vec<Skill>>,
    profiles: HashMap<String, Vec<Profile>>,
    defaults: HashMap<String, ProjectDefaults>,
    suggestions: HashMap<String, Vec<Suggestion>>,
    conversations: HashMap<String, ConversationAgent>,
    drafts: HashMap<DraftId, Draft>,
    usage: HashMap<String, Usage>,
    loading: HashSet<String>,
    /// Suggestion trust requests already offered for review.
    offered_reviews: HashSet<String>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ComposerStateEvent> for ComposerState {}

impl ComposerState {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![cx.subscribe(&hub, |this, _, event, cx| match event {
            HubEvent::Connected => {
                this.conversations.clear();
                for draft in this.drafts.values_mut() {
                    draft.view = None;
                }
                this.load_global(cx);
                this.loading.clear();
                let projects: Vec<String> = this.profiles.keys().cloned().collect();
                this.profiles.clear();
                for project in projects {
                    this.ensure_project(&project, cx);
                }
                cx.notify();
            }
            HubEvent::WorkbenchConnected => this.load_workbench(cx),
            HubEvent::DraftClosed(id) => this.forget_draft(id, cx),
            HubEvent::DraftSent { .. }
            | HubEvent::FileOpened { .. }
            | HubEvent::FolderOpened(_)
            | HubEvent::CloseGuard(_)
            | HubEvent::OpenReview { .. } => {}
            HubEvent::AgentConfigurationChanged(notice) => {
                match &notice.scope {
                    AgentConfigurationChangedNoticeScope::Conversation { conversation_id } => {
                        this.refresh_conversation(conversation_id, cx);
                    }
                    // A user or project document changes what every draft and
                    // conversation resolves to.
                    _ => {
                        this.conversations.clear();
                        for draft in this.drafts.values_mut() {
                            draft.view = None;
                        }
                    }
                }
                cx.notify();
            }
            HubEvent::ConversationDefaultsChanged => {
                this.defaults.clear();
                this.loading.retain(|key| !key.starts_with("defaults:"));
                cx.notify();
            }
            HubEvent::WorkbenchNotice { event_type, .. } => {
                if event_type.starts_with("agentProfiles.") || event_type == "configuration.decided"
                {
                    this.profiles.clear();
                    this.loading.retain(|key| !key.starts_with("profiles:"));
                    cx.notify();
                } else if matches!(
                    event_type.as_str(),
                    "providers.catalog_changed" | "auth.providers_changed"
                ) {
                    this.load_global(cx);
                    this.load_workbench(cx);
                } else if event_type.starts_with("promptSuggestion") {
                    this.suggestions.clear();
                    this.loading.retain(|key| !key.starts_with("suggestions:"));
                    cx.notify();
                }
            }
        })];
        let mut this = Self {
            hub,
            models: Vec::new(),
            configured_providers: None,
            rule_sets: Vec::new(),
            slash: Vec::new(),
            skills: HashMap::new(),
            profiles: HashMap::new(),
            defaults: HashMap::new(),
            suggestions: HashMap::new(),
            conversations: HashMap::new(),
            drafts: HashMap::new(),
            usage: HashMap::new(),
            offered_reviews: HashSet::new(),
            loading: HashSet::new(),
            _subscriptions: subscriptions,
        };
        this.load_global(cx);
        this.load_workbench(cx);
        this
    }

    fn client(&self, cx: &gpui::App) -> Client {
        self.hub.read(cx).client()
    }

    fn workbench(&self, cx: &gpui::App) -> Client {
        self.hub.read(cx).workbench.clone()
    }

    fn fail(&mut self, what: &str, error: impl std::fmt::Display, cx: &mut Context<Self>) {
        let text = format!("{what}: {error}");
        tracing::warn!("{text}");
        cx.emit(ComposerStateEvent::Error(text));
    }

    // --- loading -----------------------------------------------------------

    fn load_global(&mut self, cx: &mut Context<Self>) {
        let client = self.client(cx);
        cx.spawn(async move |this, cx| {
            let models = client
                .request::<ModelList>(&ModelListParams::default())
                .await;
            let rule_sets = client
                .request::<PermissionRuleSetList>(&PermissionRuleSetListParams::default())
                .await;
            let slash = client
                .request::<CompletionSlashList>(&CompletionSlashListParams::default())
                .await;
            let _ = this.update(cx, |this, cx| {
                match models {
                    Ok(result) => this.models = result.models,
                    Err(e) => tracing::warn!("model.list: {e}"),
                }
                match rule_sets {
                    Ok(result) => this.rule_sets = result.rule_sets,
                    Err(e) => tracing::warn!("permissionRuleSet.list: {e}"),
                }
                match slash {
                    Ok(result) => this.slash = result.items,
                    Err(e) => tracing::warn!("completion.slash.list: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Re-reads the permission rule sets (and the other global catalogs).
    pub fn reload_rule_sets(&mut self, cx: &mut Context<Self>) {
        self.load_global(cx);
    }

    fn load_workbench(&mut self, cx: &mut Context<Self>) {
        let workbench = self.workbench(cx);
        cx.spawn(async move |this, cx| {
            let providers = workbench
                .request::<AuthProvidersList>(&AuthProvidersListParams(Default::default()))
                .await;
            let _ = this.update(cx, |this, cx| {
                match providers {
                    Ok(result) => {
                        this.configured_providers = Some(
                            result
                                .providers
                                .into_iter()
                                .filter(|p| p.configured)
                                .map(|p| p.provider)
                                .collect(),
                        )
                    }
                    Err(e) => tracing::warn!("auth.providers.list: {e}"),
                }
                // Profiles and suggestions come from the workbench channel too.
                this.profiles.clear();
                this.suggestions.clear();
                this.loading
                    .retain(|k| !k.starts_with("profiles:") && !k.starts_with("suggestions:"));
                cx.notify();
            });
        })
        .detach();
    }

    /// Starts loading what `project_id` needs that is not loaded yet.
    pub fn ensure_project(&mut self, project_id: &str, cx: &mut Context<Self>) {
        let pid = project_id.to_string();
        if !self.skills.contains_key(&pid) && self.loading.insert(format!("skills:{pid}")) {
            let client = self.client(cx);
            let pid = pid.clone();
            cx.spawn(async move |this, cx| {
                let result = client
                    .request::<SkillList>(&SkillListParams {
                        project_id: Some(pid.clone()),
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.loading.remove(&format!("skills:{pid}"));
                    match result {
                        Ok(result) => {
                            this.skills.insert(pid, result.skills);
                            cx.notify();
                        }
                        Err(e) => tracing::warn!("skill.list: {e}"),
                    }
                });
            })
            .detach();
        }
        if !self.profiles.contains_key(&pid) && self.loading.insert(format!("profiles:{pid}")) {
            let workbench = self.workbench(cx);
            let pid = pid.clone();
            cx.spawn(async move |this, cx| {
                let result = workbench
                    .request_json::<AgentProfilesList>(json!({
                        "scope": { "scope": "project", "projectId": pid }
                    }))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.loading.remove(&format!("profiles:{pid}"));
                    match result {
                        Ok(result) => {
                            let profiles = result["profiles"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Profile::from_json)
                                .collect();
                            this.profiles.insert(pid, profiles);
                            cx.notify();
                        }
                        Err(e) => tracing::warn!("agentProfiles.list: {e}"),
                    }
                });
            })
            .detach();
        }
        if !self.defaults.contains_key(&pid) && self.loading.insert(format!("defaults:{pid}")) {
            let client = self.client(cx);
            let pid = pid.clone();
            cx.spawn(async move |this, cx| {
                let result = client
                    .request_json::<ConversationDefaultsGet>(json!({
                        "scope": { "scope": "project", "projectId": pid }
                    }))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.loading.remove(&format!("defaults:{pid}"));
                    match result {
                        Ok(result) => {
                            let scoped_models = result["effective"]["scopedModels"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|m| {
                                    Some(ModelRef {
                                        provider: m["provider"].as_str()?.to_string(),
                                        model_id: m["modelId"].as_str()?.to_string(),
                                    })
                                })
                                .collect();
                            let default_profile = result["effective"]["defaultAgentProfile"]
                                .as_str()
                                .map(str::to_string);
                            this.defaults.insert(
                                pid,
                                ProjectDefaults {
                                    scoped_models,
                                    default_profile,
                                },
                            );
                            cx.notify();
                        }
                        Err(e) => tracing::warn!("conversationDefaults.get: {e}"),
                    }
                });
            })
            .detach();
        }
    }

    /// Starts loading the agent configuration of `target` if needed.
    pub fn ensure_target(&mut self, target: &Target, cx: &mut Context<Self>) {
        match target {
            Target::Conversation(id) => {
                if !self.conversations.contains_key(id)
                    && self.loading.insert(format!("conversation:{id}"))
                {
                    self.load_conversation(id.clone(), cx);
                }
            }
            Target::Draft { id, project_id } => {
                // A draft started from a launchpad starter begins with its profile.
                let starter = self
                    .hub
                    .read(cx)
                    .tabs(cx)
                    .draft(id)
                    .and_then(|d| d.profile.clone());
                let draft = self.drafts.entry(id.clone()).or_insert_with(|| Draft {
                    profile: starter,
                    ..Draft::default()
                });
                if draft.view.is_none() && self.loading.insert(format!("draft:{id}")) {
                    self.resolve_draft(id.clone(), project_id.clone(), cx);
                }
            }
        }
    }

    /// Reloads a cached conversation's configuration in place: the composer
    /// keeps showing the current one until the new one arrives.
    fn refresh_conversation(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.conversations.contains_key(id) && self.loading.insert(format!("conversation:{id}"))
        {
            self.load_conversation(id.to_string(), cx);
        }
    }

    fn load_conversation(&mut self, id: String, cx: &mut Context<Self>) {
        let client = self.client(cx);
        cx.spawn(async move |this, cx| {
            let effective = client
                .request_json::<AgentConfigurationGetEffective>(json!({ "conversationId": id }))
                .await;
            let document = client
                .request_json::<AgentConfigurationGet>(json!({
                    "scope": { "scope": "conversation", "conversationId": id }
                }))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.loading.remove(&format!("conversation:{id}"));
                let effective = match effective {
                    Ok(value) if value["status"] == "available" => value,
                    Ok(_) => return,
                    Err(e) => return tracing::warn!(conversation_id = %id, "agentConfiguration.getEffective: {e}"),
                };
                let (overrides, version) = match document {
                    Ok(doc) if doc["status"] == "available" => (
                        doc["overrides"].clone(),
                        Some((
                            doc["source"]["revision"].as_u64().unwrap_or(0),
                            doc["source"]["digest"]
                                .as_str()
                                .unwrap_or("missing")
                                .to_string(),
                        )),
                    ),
                    _ => (json!({}), None),
                };
                this.conversations.insert(
                    id,
                    ConversationAgent {
                        view: AgentView {
                            resolution: Resolution::from_json(&effective["resolution"]),
                            profile: effective["appliedProfile"]["name"]
                                .as_str()
                                .map(str::to_string),
                            overrides,
                            child: effective["role"] == "child",
                        },
                        version,
                    },
                );
                cx.notify();
            });
        })
        .detach();
    }

    fn resolve_draft(&mut self, id: DraftId, project_id: String, cx: &mut Context<Self>) {
        let client = self.client(cx);
        let draft = self.drafts.entry(id.clone()).or_default();
        draft.generation += 1;
        let generation = draft.generation;
        let mut params = json!({ "projectId": project_id, "overrides": draft.overrides });
        if let Some(profile) = &draft.profile
            && let Some(p) = self
                .profiles
                .get(&project_id)
                .and_then(|list| list.iter().find(|p| &p.name == profile))
        {
            params["agentProfile"] = json!({ "name": p.name, "digest": p.digest });
        }
        cx.spawn(async move |this, cx| {
            let result = client
                .request_json::<AgentConfigurationResolveProject>(params)
                .await;
            let _ = this.update(cx, |this, cx| {
                this.loading.remove(&format!("draft:{id}"));
                let Some(draft) = this.drafts.get_mut(&id) else {
                    return;
                };
                if draft.generation != generation {
                    return;
                }
                match result {
                    Ok(value) if value["status"] == "available" => {
                        draft.view = Some(AgentView {
                            resolution: Resolution::from_json(&value["resolution"]),
                            profile: value["appliedProfile"]["name"].as_str().map(str::to_string),
                            overrides: draft.overrides.clone(),
                            child: false,
                        });
                        cx.notify();
                    }
                    Ok(value) => tracing::warn!("resolveProject unavailable: {value}"),
                    Err(e) => this.fail("Could not resolve the agent settings", e, cx),
                }
            });
        })
        .detach();
    }

    /// A suggestion that waits for review opens the review dialog once,
    /// unless a dialog is already open.
    fn offer_reviews(
        &mut self,
        requests: &[TrustRequest],
        project_id: &str,
        cx: &mut Context<Self>,
    ) {
        if ModalLayer::is_open(cx) {
            return;
        }
        let targets: Vec<ConfigurationReviewTarget> = requests
            .iter()
            .filter(|request| self.offered_reviews.insert(request.trust_id.clone()))
            .filter_map(|request| suggestion_target(request, project_id))
            .collect();
        if !targets.is_empty() {
            self.hub
                .update(cx, |hub, cx| hub.open_review(targets, 0, cx));
        }
    }

    /// Fetches prompt suggestions for a project (and conversation), unless
    /// they are up to date or on their way.
    pub fn load_suggestions(
        &mut self,
        project_id: &str,
        conversation_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let key = format!("{project_id}:{}", conversation_id.unwrap_or(""));
        if !self.loading.insert(format!("suggestions:{key}")) {
            return;
        }
        let workbench = self.workbench(cx);
        let params = PromptSuggestionListForProjectParams {
            project_id: project_id.to_string(),
            conversation_id: conversation_id.map(str::to_string),
        };
        cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<PromptSuggestionListForProject>(&params)
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(result) => {
                    this.offer_reviews(&result.trust_requests, &params.project_id, cx);
                    let mut list = result.suggestions;
                    list.sort_by(|a, b| a.order.total_cmp(&b.order));
                    this.suggestions.insert(key, list);
                    cx.notify();
                }
                Err(e) => {
                    tracing::warn!("promptSuggestion.listForProject: {e}");
                    this.loading.remove(&format!("suggestions:{key}"));
                }
            });
        })
        .detach();
    }

    /// Lets the next [`Self::load_suggestions`] of each target fetch again
    /// (the git state they depend on may have changed). The old ones stay
    /// until then, so the chips do not flicker.
    pub fn invalidate_suggestions(&mut self, cx: &mut Context<Self>) {
        self.loading.retain(|k| !k.starts_with("suggestions:"));
        cx.notify();
    }

    pub fn load_usage(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        let client = self.client(cx);
        let id = conversation_id.to_string();
        cx.spawn(async move |this, cx| {
            let result = client
                .request::<ConversationGetUsage>(&ConversationGetSnapshotParams {
                    conversation_id: id.clone(),
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(usage) = result {
                    this.usage.insert(id, usage);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // --- reads -------------------------------------------------------------

    pub fn view(&self, target: &Target) -> Option<&AgentView> {
        match target {
            Target::Conversation(id) => self.conversations.get(id).map(|c| &c.view),
            Target::Draft { id, .. } => self.drafts.get(id)?.view.as_ref(),
        }
    }

    pub fn suggestions(
        &self,
        project_id: &str,
        conversation_id: Option<&str>,
    ) -> Option<&[Suggestion]> {
        self.suggestions
            .get(&format!("{project_id}:{}", conversation_id.unwrap_or("")))
            .map(Vec::as_slice)
    }

    pub fn usage(&self, conversation_id: &str) -> Option<&Usage> {
        self.usage.get(conversation_id)
    }

    /// Models the composer offers: configured providers (plus test models),
    /// narrowed to the project's scoped models when it has any.
    pub fn models(&self, project_id: Option<&str>) -> Vec<&ModelInfo> {
        let scoped = project_id
            .and_then(|p| self.defaults.get(p))
            .map(|d| d.scoped_models.as_slice())
            .unwrap_or_default();
        usable_models(&self.models, self.configured_providers.as_ref(), scoped)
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

    pub fn profiles(&self, project_id: &str) -> &[Profile] {
        self.profiles
            .get(project_id)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// The project's default agent profile, once its defaults loaded.
    pub fn default_profile(&self, project_id: &str) -> Option<&str> {
        self.defaults.get(project_id)?.default_profile.as_deref()
    }

    pub fn skills(&self, project_id: &str) -> &[Skill] {
        self.skills
            .get(project_id)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// What a draft sends with `conversation.create`.
    pub fn draft_launch(&self, id: &str, project_id: &str) -> DraftLaunch {
        let Some(draft) = self.drafts.get(id) else {
            return DraftLaunch {
                overrides: json!({}),
                profile: None,
            };
        };
        let profile = draft.profile.as_ref().and_then(|name| {
            self.profiles(project_id)
                .iter()
                .find(|p| &p.name == name)
                .map(|p| (p.name.clone(), p.digest.clone()))
        });
        DraftLaunch {
            overrides: draft.overrides.clone(),
            profile,
        }
    }

    /// Drops a draft's settings (it was sent, or its tab closed).
    pub fn forget_draft(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.drafts.remove(id).is_some() {
            self.loading.remove(&format!("draft:{id}"));
            cx.notify();
        }
    }

    // --- writes ------------------------------------------------------------

    /// Applies `changes` (pointer, value) and `resets` (pointers) to the
    /// target's overrides.
    pub fn patch(
        &mut self,
        target: &Target,
        changes: Vec<(String, Value)>,
        resets: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        match target {
            Target::Draft { id, project_id } => {
                let draft = self.drafts.entry(id.clone()).or_default();
                for pointer in &resets {
                    remove_pointer(&mut draft.overrides, pointer);
                }
                for (pointer, value) in &changes {
                    set_pointer(&mut draft.overrides, pointer, value.clone());
                }
                if let Some(view) = &mut draft.view {
                    view.overrides = draft.overrides.clone();
                    for (pointer, value) in &changes {
                        view.resolution.set_setting(pointer, value.clone());
                    }
                }
                self.resolve_draft(id.clone(), project_id.clone(), cx);
            }
            Target::Conversation(id) => {
                if let Some(agent) = self.conversations.get_mut(id) {
                    apply_locally(&mut agent.view, &changes, &resets);
                }
                self.save_conversation(id.clone(), changes, resets, true, cx)
            }
        }
        cx.notify();
    }

    fn save_conversation(
        &mut self,
        id: String,
        changes: Vec<(String, Value)>,
        resets: Vec<String>,
        retry: bool,
        cx: &mut Context<Self>,
    ) {
        let client = self.client(cx);
        let (revision, digest) = self
            .conversations
            .get(&id)
            .and_then(|c| c.version.clone())
            .unwrap_or((0, "missing".to_string()));
        let mut document = json!({});
        for (pointer, value) in &changes {
            set_pointer(&mut document, pointer, value.clone());
        }
        let params = json!({
            "scope": { "scope": "conversation", "conversationId": id },
            "expectedRevision": revision,
            "expectedDigest": digest,
            "changes": document,
            "resets": resets.iter().map(|p| format!("/overrides{p}")).collect::<Vec<_>>(),
        });
        cx.spawn(async move |this, cx| {
            let result = client.request_json::<AgentConfigurationSave>(params).await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(value) if value["status"] == "saved" => {}
                    Ok(value) if value["status"] == "conflict" && retry => {
                        // Someone else wrote first: reload the version, then retry once.
                        let client = this.client(cx);
                        let id2 = id.clone();
                        cx.spawn(async move |this, cx| {
                            let doc = client
                                .request_json::<AgentConfigurationGet>(json!({
                                    "scope": { "scope": "conversation", "conversationId": id2 }
                                }))
                                .await;
                            let _ = this.update(cx, |this, cx| {
                                if let (Ok(doc), Some(agent)) =
                                    (doc, this.conversations.get_mut(&id2))
                                {
                                    agent.version = Some((
                                        doc["source"]["revision"].as_u64().unwrap_or(0),
                                        doc["source"]["digest"]
                                            .as_str()
                                            .unwrap_or("missing")
                                            .to_string(),
                                    ));
                                }
                                this.save_conversation(id2, changes, resets, false, cx);
                            });
                        })
                        .detach();
                        return;
                    }
                    Ok(value) => {
                        let message = value["diagnostics"][0]["message"]
                            .as_str()
                            .or_else(|| value["diagnostics"][0]["code"].as_str())
                            .unwrap_or("the change was refused")
                            .to_string();
                        this.fail("Could not change the agent settings", message, cx);
                    }
                    Err(e) => this.fail("Could not change the agent settings", e, cx),
                }
                // The notice also arrives, but reload now for a prompt update.
                this.refresh_conversation(&id, cx);
            });
        })
        .detach();
    }

    pub fn set_model(
        &mut self,
        target: &Target,
        model: ModelRef,
        level: ThinkingLevel,
        cx: &mut Context<Self>,
    ) {
        let level = level.clamp_to(&self.supported_levels(&model));
        self.patch(
            target,
            vec![
                ("/model".into(), model.to_json()),
                ("/reasoningLevel".into(), json!(level.key())),
            ],
            Vec::new(),
            cx,
        );
    }

    pub fn set_reasoning(&mut self, target: &Target, level: ThinkingLevel, cx: &mut Context<Self>) {
        self.patch(
            target,
            vec![("/reasoningLevel".into(), json!(level.key()))],
            Vec::new(),
            cx,
        );
    }

    pub fn set_permission(&mut self, target: &Target, id: &str, cx: &mut Context<Self>) {
        self.patch(
            target,
            vec![("/permissionRuleSetId".into(), json!(id))],
            Vec::new(),
            cx,
        );
    }

    pub fn set_skill(
        &mut self,
        target: &Target,
        skill: &Skill,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let kind = super::settings::skill_kind(&skill.source.to_string()).to_string();
        let pointer = format!("/skills/{}/{}", escape(&kind), escape(&skill.name));
        self.patch(target, vec![(pointer, json!(enabled))], Vec::new(), cx);
    }

    pub fn set_subagent(
        &mut self,
        target: &Target,
        name: &str,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let pointer = format!("/subagents/{}/enabled", escape(name));
        self.patch(target, vec![(pointer, json!(enabled))], Vec::new(), cx);
    }

    pub fn set_delegation(&mut self, target: &Target, enabled: bool, cx: &mut Context<Self>) {
        self.patch(
            target,
            vec![("/tools/subagents/enabled".into(), json!(enabled))],
            Vec::new(),
            cx,
        );
    }

    /// Resets every override under `prefix` (`/skills`, `/subagents`, or
    /// `""` for everything).
    pub fn reset(&mut self, target: &Target, prefix: &str, cx: &mut Context<Self>) {
        let Some(view) = self.view(target) else {
            return;
        };
        let resets: Vec<String> = override_paths(&view.overrides)
            .into_iter()
            .map(|p| p.trim_start_matches("/overrides").to_string())
            .filter(|p| p.starts_with(prefix))
            .collect();
        if !resets.is_empty() {
            self.patch(target, Vec::new(), resets, cx);
        }
    }

    /// Switches the agent profile: on a draft, the next resolve uses it; on a
    /// conversation, previews the transition and applies it.
    pub fn set_profile(&mut self, target: &Target, name: &str, cx: &mut Context<Self>) {
        match target {
            Target::Draft { id, project_id } => {
                let draft = self.drafts.entry(id.clone()).or_default();
                draft.profile = Some(name.to_string());
                self.resolve_draft(id.clone(), project_id.clone(), cx);
            }
            Target::Conversation(id) => {
                let client = self.client(cx);
                let id = id.clone();
                let name = name.to_string();
                cx.spawn(async move |this, cx| {
                    let result = async {
                        let preview = client
                            .request_json::<ConversationPreviewAgentProfile>(json!({
                                "conversationId": id, "profile": name
                            }))
                            .await
                            .map_err(|e| e.to_string())?;
                        if preview["status"] != "ready" {
                            return Err(preview["reason"]
                                .as_str()
                                .or_else(|| preview["diagnostics"][0]["code"].as_str())
                                .unwrap_or("the profile cannot be applied")
                                .replace('_', " "));
                        }
                        let p = &preview["preview"];
                        let applied = client
                            .request_json::<ConversationSetAgentProfile>(json!({
                                "conversationId": id,
                                "action": "switch",
                                "targetProfile": p["targetProfile"],
                                "expectedRevision": p["expectedRevision"],
                                "expectedDigest": p["expectedDigest"],
                            }))
                            .await
                            .map_err(|e| e.to_string())?;
                        if applied["status"] != "applied" {
                            return Err(applied["reason"]
                                .as_str()
                                .unwrap_or("the profile changed; try again")
                                .replace('_', " "));
                        }
                        Ok(())
                    }
                    .await;
                    let _ = this.update(cx, |this, cx| {
                        if let Err(e) = result {
                            this.fail(&format!("Could not switch to {name}"), e, cx);
                        }
                        this.conversations.remove(&id);
                        this.ensure_target(&Target::Conversation(id), cx);
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }
}

/// The web's `scopedUsableModelOptions`: models of configured providers,
/// narrowed to `scoped` when set. Keyless dev models (`faux`, e.g. the
/// Scripted Bench model) are offered regardless: they are never part of a
/// configured scope.
pub(crate) fn usable_models<'a>(
    models: &'a [ModelInfo],
    configured: Option<&HashSet<String>>,
    scoped: &[ModelRef],
) -> Vec<&'a ModelInfo> {
    models
        .iter()
        .filter(|m| {
            m.faux == Some(true)
                || configured.is_none_or(|configured| configured.contains(&m.provider))
        })
        .filter(|m| {
            m.faux == Some(true)
                || scoped.is_empty()
                || scoped
                    .iter()
                    .any(|s| s.provider == m.provider && s.model_id == m.model_id)
        })
        .collect()
}

/// A change to a target's settings, shown before the server confirms it.
/// Resets only drop the override; what they resolve to comes with the reload.
fn apply_locally(view: &mut AgentView, changes: &[(String, Value)], resets: &[String]) {
    for pointer in resets {
        remove_pointer(&mut view.overrides, pointer);
    }
    for (pointer, value) in changes {
        set_pointer(&mut view.overrides, pointer, value.clone());
        view.resolution.set_setting(pointer, value.clone());
    }
}

/// The review target of a suggestion's trust request.
fn suggestion_target(
    request: &TrustRequest,
    project_id: &str,
) -> Option<ConfigurationReviewTarget> {
    let (scope, project_id) = match request.source_kind {
        SourceKind::User => (ConfigurationReviewTargetScope::User, None),
        SourceKind::Project => (
            ConfigurationReviewTargetScope::Project,
            Some(
                request
                    .project_id
                    .clone()
                    .unwrap_or_else(|| project_id.to_string()),
            ),
        ),
        _ => return None,
    };
    Some(ConfigurationReviewTarget {
        id: request.name.clone(),
        kind: ConfigurationReviewTargetKind::PromptSuggestion,
        project_id,
        scope,
    })
}

#[cfg(test)]
#[path = "tests/state.rs"]
mod tests;
