//! The scoped configuration authority. It performs no execution admission and never loads a
//! profile definition for an already applied snapshot. Port of `agent-configuration-service.ts`,
//! `agent-document-transactions.ts`, `agent-layers.ts`, `creation-preferences.ts` and
//! `conversation-context.ts`.

use nerve_compat::json::WholeNumber as _;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

use futures::future::BoxFuture;
use indexmap::IndexMap;
use nerve_contracts::{
    AgentMutation, ConversationAgentContext, ConversationDefaults, TrustState, TrustedResourceKind,
};
use serde_json::{Map, Value, json};

use super::documents::{
    AgentDocuments, Changed, CreationDocuments, Files, Target, diagnostic, health_diagnostics,
    without_transition,
};
use super::normalize::{normalize_creation_overrides, normalize_overrides};
use super::profiles::{Lookup, ProfileCatalog};
use super::resources::{Layers, ResourceSource, Snapshot};
use super::settings::{Mutation, apply_mutation};
use super::summary::SummaryCache;
use crate::error::{ConfigError, Result};
use crate::fence::{Counter, Fence};
use crate::ports::ConversationFacts;
use crate::project::types;
use crate::schema;
use crate::store::{Expected, Health, Loaded, Saved, ScopedStore, digest_bytes};
use crate::trust::to_trusted_digest;

/// What a change event is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    Agent,
    ConversationDefaults,
    Profiles,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServiceEvent {
    Changed(Domain, Target),
    /// Creation preferences were loaded or replaced: admission has to look again, clients are
    /// only told about saves and reloads ([`ServiceEvent::Changed`]).
    CreationActivated,
    /// The summary of a conversation changed.
    Summary(String),
}

pub type Listener = Arc<dyn Fn(&ServiceEvent) + Send + Sync>;

/// One document that takes part in a resolution.
#[derive(Debug, Clone)]
pub struct Layer {
    pub target: Target,
    pub path: String,
    pub generation: u64,
    pub revision: u64,
    pub digest: String,
    pub document: Value,
}

impl Layer {
    pub(super) fn of(target: &Target, loaded: &Loaded) -> Self {
        Self {
            target: target.clone(),
            path: loaded.path.to_string_lossy().into_owned(),
            generation: loaded.generation,
            revision: loaded.revision,
            digest: loaded.digest.clone(),
            document: loaded.document.clone(),
        }
    }

    fn overrides(&self) -> &Value {
        &self.document["overrides"]
    }
}

fn overrides_of<'a>(layers: &'a [Layer], scope: &str) -> Option<&'a Value> {
    layers
        .iter()
        .find(|layer| layer.target.name() == scope)
        .map(Layer::overrides)
}

#[derive(Debug, Clone)]
pub enum Effective {
    Available {
        conversation_id: String,
        child: bool,
        resolution: super::resolve::Resolved,
        diagnostics: Vec<Value>,
        sources: Vec<Layer>,
    },
    Unavailable {
        conversation_id: String,
        diagnostics: Vec<Value>,
    },
}

impl Effective {
    pub fn diagnostics(&self) -> &[Value] {
        match self {
            Self::Available { diagnostics, .. } | Self::Unavailable { diagnostics, .. } => {
                diagnostics
            }
        }
    }

    /// The effective settings, when available.
    pub fn settings(&self) -> Option<&Value> {
        match self {
            Self::Available { resolution, .. } => Some(&resolution.settings),
            Self::Unavailable { .. } => None,
        }
    }

    pub fn conversation_document(&self) -> Option<&Layer> {
        match self {
            Self::Available { sources, .. } => sources
                .iter()
                .find(|layer| layer.target.name() == "conversation"),
            Self::Unavailable { .. } => None,
        }
    }
}

/// An effective view and whether it still holds.
#[derive(Debug, Clone)]
pub struct Captured {
    pub view: Effective,
    pub fence: Fence,
}

/// What a new conversation resolves from: defaults only, never a parent's choices.
#[derive(Debug, Clone)]
pub struct Defaults {
    pub user: Value,
    pub project: Value,
    pub snapshot: Snapshot,
    pub fence: Fence,
}

struct Inner {
    files: Files,
    agents: ScopedStore<AgentDocuments>,
    creation: ScopedStore<CreationDocuments>,
    profiles: ProfileCatalog,
    summaries: SummaryCache,
    resources: Arc<dyn ResourceSource>,
    facts: Arc<dyn ConversationFacts>,
    resource_epoch: Counter,
    listeners: RwLock<Vec<Listener>>,
    /// Documents looked at so far, for health and summary refreshes.
    agent_targets: Mutex<IndexMap<std::path::PathBuf, Target>>,
    creation_targets: Mutex<IndexMap<std::path::PathBuf, Target>>,
    guards: Arc<Mutex<HashMap<String, Fence>>>,
    creating: Mutex<HashSet<String>>,
    /// Deleted identities, never reused in this process.
    forgotten: Mutex<BTreeSet<String>>,
    deletions: Counter,
    /// The last user document this process saw trusted.
    trusted_user: Mutex<Option<Layer>>,
    /// Loaded capability files per project and folder.
    capabilities: Mutex<HashMap<(String, std::path::PathBuf), crate::project::Loaded>>,
    capability_epoch: Counter,
}

/// Cloning shares the service.
#[derive(Clone)]
pub struct AgentService {
    inner: Arc<Inner>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn emit(listeners: &RwLock<Vec<Listener>>, event: &ServiceEvent) {
    let listeners = listeners
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    for listener in listeners {
        listener(event);
    }
}

fn change_of(
    value: impl FnOnce(Value) -> BoxFuture<'static, Result<Value>> + Send + 'static,
) -> crate::store::Change {
    Box::new(value)
}

/// The dependencies of a document, lowest first, including itself.
fn dependencies(target: &Target) -> Vec<Target> {
    match target {
        Target::User => vec![Target::User],
        Target::Project(_) => vec![Target::User, target.clone()],
        Target::Conversation { child: true, .. } => vec![target.clone()],
        Target::Conversation { project_id, .. } => vec![
            Target::User,
            Target::Project(project_id.clone()),
            target.clone(),
        ],
    }
}

fn is_child(target: &Target) -> bool {
    matches!(target, Target::Conversation { child: true, .. })
}

fn project_of(target: &Target) -> Option<&str> {
    match target {
        Target::User => None,
        Target::Project(id) => Some(id),
        Target::Conversation { project_id, .. } => Some(project_id),
    }
}

impl AgentService {
    pub fn new(
        files: Files,
        resources: Arc<dyn ResourceSource>,
        facts: Arc<dyn ConversationFacts>,
    ) -> Self {
        let listeners: Arc<RwLock<Vec<Listener>>> = Arc::default();
        let events = |domain: Domain| -> Changed {
            let listeners = listeners.clone();
            Arc::new(move |target: &Target| {
                emit(&listeners, &ServiceEvent::Changed(domain, target.clone()));
            })
        };
        let guards: Arc<Mutex<HashMap<String, Fence>>> = Arc::default();
        let guarded = guards.clone();
        let agents = ScopedStore::new(AgentDocuments {
            files: files.clone(),
            guard: Arc::new(move |id| lock(&guarded).get(id).is_none_or(Fence::is_current)),
            changed: events(Domain::Agent),
        });
        let creation = ScopedStore::new(CreationDocuments {
            files: files.clone(),
            changed: {
                let listeners = listeners.clone();
                Arc::new(move |_: &Target| emit(&listeners, &ServiceEvent::CreationActivated))
            },
        });
        let profiles = ProfileCatalog::new(files.clone(), events(Domain::Profiles));
        let summaries = SummaryCache::new(files.paths.summaries());
        let service = Self {
            inner: Arc::new(Inner {
                files,
                agents,
                creation,
                profiles,
                summaries,
                resources,
                facts,
                resource_epoch: Counter::default(),
                listeners: RwLock::default(),
                agent_targets: Mutex::default(),
                creation_targets: Mutex::default(),
                guards,
                creating: Mutex::default(),
                forgotten: Mutex::default(),
                deletions: Counter::default(),
                trusted_user: Mutex::default(),
                capabilities: Mutex::default(),
                capability_epoch: Counter::default(),
            }),
        };
        // Store changes reach the service's listeners.
        let inner = Arc::downgrade(&service.inner);
        listeners
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Arc::new(move |event| {
                if let Some(inner) = inner.upgrade() {
                    emit(&inner.listeners, event);
                }
            }));
        service
    }

    pub fn subscribe(&self, listener: Listener) {
        self.inner
            .listeners
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(listener);
    }

    pub fn profiles(&self) -> &ProfileCatalog {
        &self.inner.profiles
    }

    pub fn files(&self) -> &Files {
        &self.inner.files
    }

    pub async fn initialize(&self) -> Result<Vec<Value>> {
        self.ensure_loaded(&Target::User).await?;
        self.load_creation(&Target::User).await?;
        self.inner.profiles.list(None, false).await?;
        self.inner.summaries.load().await;
        Ok(self.health())
    }

    /// The target of a conversation's document.
    pub async fn target(&self, conversation_id: &str) -> Result<Target> {
        let found = self
            .inner
            .facts
            .conversation(conversation_id)
            .await?
            .ok_or_else(|| ConfigError::msg("Conversation not found"))?;
        Ok(Target::Conversation {
            id: conversation_id.to_owned(),
            project_id: found.project_id,
            child: found.parent_id.is_some(),
        })
    }

    fn track(&self, target: &Target) -> Result<()> {
        use crate::store::Documents;
        let path = self.inner.agents.documents().path(target)?;
        lock(&self.inner.agent_targets).insert(path, target.clone());
        Ok(())
    }

    pub async fn ensure_loaded(&self, target: &Target) -> Result<Health> {
        self.track(target)?;
        self.inner.agents.ensure_loaded(target).await
    }

    fn peek(&self, target: &Target) -> Result<Health> {
        self.inner
            .agents
            .peek(target)
            .ok_or(ConfigError::Unavailable)
    }

    fn forget_capabilities(&self, project_id: &str) {
        lock(&self.inner.capabilities).retain(|(id, _), _| id != project_id);
        self.inner.capability_epoch.bump();
    }

    /// With `keep`, an invalid file never replaces a valid loaded document.
    pub async fn reload(
        &self,
        target: &Target,
        keep: bool,
        accept: Option<Arc<crate::store::Accept>>,
    ) -> Result<crate::store::KeptReload> {
        if let Some(project) = project_of(target) {
            self.forget_capabilities(project);
        }
        self.invalidate_resources();
        self.track(target)?;
        let result = if keep {
            self.inner
                .agents
                .reload_keeping_loaded(target, accept)
                .await?
        } else {
            crate::store::KeptReload {
                health: self.inner.agents.reload(target).await?,
                rejected: Vec::new(),
                concerns: Vec::new(),
            }
        };
        emit(
            &self.inner.listeners,
            &ServiceEvent::Changed(Domain::Agent, target.clone()),
        );
        Ok(result)
    }

    /// Diagnostics of the agent file as it is on disk; activates nothing.
    pub async fn inspect(
        &self,
        target: &Target,
        accept: Option<Arc<crate::store::Accept>>,
    ) -> Result<Vec<Value>> {
        use crate::store::Documents;
        let issues = self.inner.agents.inspect(target, accept).await?;
        let path = self.inner.agents.documents().path(target)?;
        Ok(super::documents::issue_diagnostics(
            target, "agent", &path, &issues, None,
        ))
    }

    pub fn invalidate_resources(&self) {
        self.inner.resource_epoch.bump();
    }

    pub fn forget_conversation(&self, id: &str) {
        lock(&self.inner.forgotten).insert(id.to_owned());
        self.inner.deletions.bump();
        lock(&self.inner.agent_targets).retain(
            |_, target| !matches!(target, Target::Conversation { id: found, .. } if found == id),
        );
        self.inner.summaries.remove(id);
        let summaries = self.inner.summaries.clone();
        tokio::spawn(async move { summaries.flush().await });
    }

    fn forgotten(&self, id: &str) -> bool {
        lock(&self.inner.forgotten).contains(id)
    }

    /// The trust state of a user or project agent file; the rest need no decision.
    pub fn trust_state(&self, target: &Target, path: &str, digest: Option<&str>) -> TrustState {
        match digest {
            Some(digest) if digest != "missing" && target.name() != "conversation" => {
                self.inner.files.trust.state(
                    TrustedResourceKind::Capabilities,
                    target.id(),
                    path,
                    &to_trusted_digest(digest),
                )
            }
            _ => TrustState::Trusted,
        }
    }

    /// The loaded file when trusted, else the last trusted version, else none. The flag says
    /// that the file on disk waits for the user.
    fn user_layer(&self, loaded: Layer) -> (Option<Layer>, bool) {
        let state = self.trust_state(&loaded.target, &loaded.path, Some(&loaded.digest));
        let mut memory = lock(&self.inner.trusted_user);
        if state == TrustState::Trusted {
            *memory = Some(loaded.clone());
            (Some(loaded), false)
        } else {
            (memory.clone(), true)
        }
    }

    /// Resolution may omit a broken or untrusted project file, never a user or conversation
    /// document.
    fn applicable_layers(&self, targets: &[Target]) -> Result<Vec<Layer>> {
        let mut layers = Vec::new();
        for target in targets {
            let health = self.peek(target)?;
            let project = matches!(target, Target::Project(_));
            let Some(loaded) = health.loaded() else {
                if project {
                    continue;
                }
                return Err(ConfigError::Unavailable);
            };
            let layer = Layer::of(target, loaded);
            match target {
                Target::User => layers.extend(self.user_layer(layer).0),
                Target::Project(_)
                    if self.trust_state(target, &layer.path, Some(&layer.digest))
                        != TrustState::Trusted => {}
                _ => layers.push(layer),
            }
        }
        Ok(layers)
    }

    /// The layers of an effective view, with diagnostics of files that wait for the user.
    fn effective_layers(
        &self,
        targets: &[Target],
        states: &[Health],
        diagnostics: &mut Vec<Value>,
    ) -> Vec<Layer> {
        use crate::store::Documents;
        let mut layers = Vec::new();
        for (target, state) in targets.iter().zip(states) {
            let path = self
                .inner
                .agents
                .documents()
                .path(target)
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default();
            let digest = match state {
                Health::Unavailable { source_digest, .. } => source_digest.clone(),
                Health::Ready(loaded) | Health::MissingOptional(loaded) => {
                    Some(loaded.digest.clone())
                }
            };
            let trust = self.trust_state(target, &path, digest.as_deref());
            if matches!(target, Target::Project(_)) && trust != TrustState::Trusted {
                let code = if trust == TrustState::Declined {
                    "project-declined"
                } else {
                    "project-needs-review"
                };
                diagnostics.push(diagnostic(target, "agent", &path, code, "", None));
                layers.push(Layer {
                    target: target.clone(),
                    path,
                    generation: state.loaded().map_or(0, |loaded| loaded.generation),
                    revision: 0,
                    digest: digest.unwrap_or_default(),
                    document: json!({"schemaVersion": 1, "revision": 0, "overrides": {}}),
                });
                continue;
            }
            let Some(loaded) = state.loaded() else {
                continue;
            };
            let layer = Layer::of(target, loaded);
            if *target != Target::User {
                layers.push(layer);
                continue;
            }
            let (kept, pending) = self.user_layer(layer);
            if pending {
                let code = if trust == TrustState::Declined {
                    "declined"
                } else {
                    "needs-review"
                };
                diagnostics.push(diagnostic(target, "agent", &path, code, "", None));
            }
            layers.extend(kept);
        }
        layers
    }

    /// The project capability file: used only while usable and its bytes are trusted.
    async fn capability_layer(&self, project_id: &str) -> Result<(Value, Vec<Value>, Fence)> {
        let project = self.inner.files.project(project_id)?;
        let key = (project.id.clone(), project.directory.clone());
        let mut fence = Fence::new();
        fence.watch(&self.inner.capability_epoch);
        fence.watch(self.inner.files.trust.generation());
        let cached = lock(&self.inner.capabilities).get(&key).cloned();
        let loaded = match cached {
            Some(loaded) => loaded,
            None => {
                let kind = types::capabilities();
                self.inner.files.migrations.register(kind.clone());
                let loaded = self
                    .inner
                    .files
                    .migrations
                    .load(&project, kind.as_ref())
                    .await;
                lock(&self.inner.capabilities).insert(key, loaded.clone());
                loaded
            }
        };
        let path = loaded.path.to_string_lossy().into_owned();
        let state = loaded.source_digest.as_ref().map(|digest| {
            self.inner.files.trust.state(
                TrustedResourceKind::Capabilities,
                Some(project_id),
                &path,
                &to_trusted_digest(digest),
            )
        });
        let trusted = state == Some(TrustState::Trusted);
        let usable = loaded.classification.usable();
        let overrides = if usable && trusted {
            loaded.value["overrides"].clone()
        } else {
            json!({})
        };
        let mut diagnostics = Vec::new();
        if !usable || (state.is_some() && !trusted) {
            let code = if loaded.classification == crate::project::Classification::Incompatible {
                "future-version"
            } else if !usable {
                "invalid-value"
            } else if state == Some(TrustState::Declined) {
                "project-declined"
            } else {
                "project-needs-review"
            };
            let target = Target::Project(project_id.to_owned());
            diagnostics.push(diagnostic(&target, "capabilities", &path, code, "", None));
        }
        Ok((overrides, diagnostics, fence))
    }

    /// Refreshes what resolution of a project needs.
    async fn prepare_resources(&self, project_id: Option<&str>) -> Result<()> {
        if let Some(project) = project_id {
            self.inner.resources.prepare(project).await?;
        }
        Ok(())
    }

    /// The first load of a profile moves the catalog, so a capture is retried.
    pub async fn snapshot(&self, project_id: Option<&str>, child: bool) -> Result<Snapshot> {
        for _ in 0..3 {
            let snapshot = self.snapshot_once(project_id, child).await?;
            if snapshot.fence.is_current() {
                return Ok(snapshot);
            }
        }
        Err(ConfigError::Unavailable)
    }

    async fn snapshot_once(&self, project_id: Option<&str>, child: bool) -> Result<Snapshot> {
        let mut fence = Fence::new();
        fence.watch(&self.inner.resource_epoch);
        fence.watch(self.inner.files.trust.generation());
        if !child {
            fence.watch(self.inner.profiles.epoch());
        }
        let (values, captured) = self.inner.resources.capture(project_id);
        fence.include(&captured);
        let mut snapshot = Snapshot {
            capabilities: json!({}),
            capability_diagnostics: Vec::new(),
            values,
            subagent_defaults: None,
            fence,
        };
        if child {
            return Ok(snapshot);
        }
        // Valid sub-agent definitions contribute defaults, not admission policy.
        let listing = self.inner.profiles.list(project_id, true).await?;
        let defaults: IndexMap<String, bool> = listing
            .profiles
            .iter()
            .filter_map(|(name, lookup)| {
                let definition = lookup.definition()?;
                Some((name.clone(), definition["enabled"] != false))
            })
            .collect();
        snapshot.subagent_defaults = Some(defaults);
        if let Some(project) = project_id {
            let (capabilities, diagnostics, fence) = self.capability_layer(project).await?;
            snapshot.capabilities = capabilities;
            snapshot.capability_diagnostics = diagnostics;
            snapshot.fence.include(&fence);
        }
        Ok(snapshot)
    }

    fn resolve_stored(
        snapshot: &Snapshot,
        child: bool,
        layers: &[Layer],
        candidate: Option<&Value>,
    ) -> Result<super::resolve::Resolved> {
        let conversation = candidate.or_else(|| {
            layers
                .iter()
                .find(|layer| layer.target.name() == "conversation")
                .map(|layer| &layer.document)
        });
        let Some(conversation) = conversation.filter(|c| c.get("appliedProfile").is_some()) else {
            return Err(ConfigError::Unavailable);
        };
        let project = if child {
            None
        } else {
            Some(snapshot.project_settings(overrides_of(layers, "project"))?)
        };
        snapshot.resolve(Layers {
            child,
            user: overrides_of(layers, "user").filter(|_| !child),
            project: project.as_ref(),
            conversation: Some(&conversation["overrides"]),
            applied_profile: Some(&conversation["appliedProfile"]),
            frozen_defaults: conversation.get("frozenDefaults"),
            launch: None,
        })
    }

    pub async fn capture_effective(&self, conversation_id: &str) -> Result<Captured> {
        let target = self.target(conversation_id).await?;
        let child = is_child(&target);
        let project_id = project_of(&target).map(str::to_owned);
        let mut deleted = Fence::new();
        deleted.watch(&self.inner.deletions);
        for _ in 0..3 {
            let mut fence = Fence::new();
            fence.watch(&self.inner.resource_epoch);
            self.prepare_resources(project_id.as_deref()).await?;
            let targets = dependencies(&target);
            for target in &targets {
                self.ensure_loaded(target).await?;
            }
            if !fence.is_current() {
                continue;
            }
            fence.include(&self.inner.agents.fence(&targets, true)?);
            let mut states = Vec::new();
            for target in &targets {
                states.push(self.peek(target)?);
            }
            let mut diagnostics: Vec<Value> = targets
                .iter()
                .zip(&states)
                .flat_map(|(target, state)| health_diagnostics(target, "agent", state))
                .collect();
            let id = conversation_id.to_owned();
            let blocked = targets.iter().zip(&states).any(|(target, state)| {
                state.loaded().is_none() && !matches!(target, Target::Project(_))
            });
            if blocked {
                let view = Effective::Unavailable {
                    conversation_id: id,
                    diagnostics,
                };
                return Ok(Captured { view, fence });
            }
            let layers = self.effective_layers(&targets, &states, &mut diagnostics);
            let snapshot = self.snapshot(project_id.as_deref(), child).await?;
            diagnostics.extend(snapshot.capability_diagnostics.iter().cloned());
            let resolution = Self::resolve_stored(&snapshot, child, &layers, None)?;
            fence.include(&snapshot.fence);
            if !fence.is_current() {
                continue;
            }
            for issue in &resolution.diagnostics {
                use crate::store::Documents;
                let source = resolution.provenance.get(&issue.pointer).map(|p| p.source);
                let at = targets
                    .iter()
                    .find(|t| Some(t.name()) == source)
                    .unwrap_or(&target);
                let path = self.inner.agents.documents().path(at)?;
                diagnostics.push(diagnostic(
                    at,
                    "agent",
                    &path.to_string_lossy(),
                    issue.code,
                    &issue.pointer,
                    Some(1.0),
                ));
            }
            let view = Effective::Available {
                conversation_id: id,
                child,
                resolution,
                diagnostics,
                sources: layers,
            };
            self.publish_summary(&view);
            if self.forgotten(conversation_id) {
                fence.probe(|| false);
            }
            let inner = Arc::downgrade(&self.inner);
            let id = conversation_id.to_owned();
            fence.probe(move || {
                inner
                    .upgrade()
                    .is_some_and(|inner| !lock(&inner.forgotten).contains(&id))
            });
            return Ok(Captured { view, fence });
        }
        use crate::store::Documents;
        let path = self.inner.agents.documents().path(&target)?;
        let mut fence = Fence::new();
        fence.probe(|| false);
        Ok(Captured {
            view: Effective::Unavailable {
                conversation_id: conversation_id.to_owned(),
                diagnostics: vec![diagnostic(
                    &target,
                    "agent",
                    &path.to_string_lossy(),
                    "dependencies-changing",
                    "",
                    None,
                )],
            },
            fence,
        })
    }

    pub async fn effective(&self, conversation_id: &str) -> Result<Effective> {
        Ok(self.capture_effective(conversation_id).await?.view)
    }

    fn publish_summary(&self, view: &Effective) {
        let Effective::Available {
            conversation_id: id,
            resolution,
            ..
        } = view
        else {
            return;
        };
        if self.forgotten(id) {
            return;
        }
        let changed = if resolution
            .diagnostics
            .iter()
            .any(|issue| issue.code != "reasoning-adjusted")
        {
            self.inner.summaries.remove(id)
        } else {
            let Some(layer) = view
                .conversation_document()
                .filter(|layer| layer.document.get("appliedProfile").is_some())
            else {
                return;
            };
            let settings = &resolution.settings;
            let mut summary = Map::new();
            summary.insert("observedDigest".into(), layer.digest.clone().into());
            for key in ["model", "reasoningLevel", "permissionRuleSetId"] {
                if let Some(value) = settings.get(key).filter(|v| !v.is_null()) {
                    summary.insert(key.into(), value.clone());
                }
            }
            if let Some(name) = layer.document["appliedProfile"]["name"].as_str() {
                summary.insert("agentProfile".into(), name.into());
            }
            self.inner.summaries.set(id, summary.into())
        };
        if changed {
            emit(&self.inner.listeners, &ServiceEvent::Summary(id.clone()));
            let summaries = self.inner.summaries.clone();
            tokio::spawn(async move { summaries.flush().await });
        }
    }

    /// The cached display summary, without its digest. Memory only.
    pub fn summary(&self, conversation_id: &str) -> Value {
        let mut summary = self
            .inner
            .summaries
            .get(conversation_id)
            .unwrap_or_else(|| json!({}));
        if let Some(object) = summary.as_object_mut() {
            object.shift_remove("observedDigest");
        }
        summary
    }

    pub async fn flush_summaries(&self) -> bool {
        self.inner.summaries.flush().await
    }

    pub async fn capture_defaults(&self, project_id: &str) -> Result<Defaults> {
        for _ in 0..3 {
            let mut fence = Fence::new();
            fence.watch(&self.inner.resource_epoch);
            self.prepare_resources(Some(project_id)).await?;
            let targets = [Target::User, Target::Project(project_id.to_owned())];
            for target in &targets {
                self.ensure_loaded(target).await?;
            }
            if !fence.is_current() {
                continue;
            }
            let layers = self.applicable_layers(&targets)?;
            let snapshot = self.snapshot(Some(project_id), false).await?;
            fence.include(&self.inner.agents.fence(&targets, true)?);
            fence.include(&snapshot.fence);
            let user = overrides_of(&layers, "user")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let project = snapshot.project_settings(overrides_of(&layers, "project"))?;
            return Ok(Defaults {
                user,
                project,
                snapshot,
                fence,
            });
        }
        Err(ConfigError::Unavailable)
    }

    /// The settings a document's scope would have without the document's own choices.
    fn inherited_for(
        &self,
        target: &Target,
        document: &Value,
        layers: &[Layer],
        snapshot: &Snapshot,
    ) -> Result<Value> {
        let child = is_child(target);
        if target.name() == "conversation" && document.get("appliedProfile").is_some() {
            let project = if child {
                None
            } else {
                Some(snapshot.project_settings(overrides_of(layers, "project"))?)
            };
            return snapshot.inherited(Layers {
                child,
                user: overrides_of(layers, "user").filter(|_| !child),
                project: project.as_ref(),
                conversation: None,
                applied_profile: Some(&document["appliedProfile"]),
                frozen_defaults: document.get("frozenDefaults"),
                launch: None,
            });
        }
        let project_scope = matches!(target, Target::Project(_));
        Ok(snapshot
            .resolve(Layers {
                user: overrides_of(layers, "user").filter(|_| project_scope),
                project: project_scope.then_some(&snapshot.capabilities),
                ..Layers::default()
            })?
            .settings)
    }

    pub async fn inherited_settings(&self, target: &Target) -> Result<Value> {
        let project = project_of(target);
        self.prepare_resources(project).await?;
        let targets = dependencies(target);
        for target in &targets {
            self.ensure_loaded(target).await?;
        }
        let layers = self.applicable_layers(&targets)?;
        let health = self.peek(target)?;
        let document = health.loaded().ok_or(ConfigError::Unavailable)?;
        let snapshot = self.snapshot(project, is_child(target)).await?;
        self.inherited_for(target, &document.document, &layers, &snapshot)
    }

    fn normalized(
        &self,
        target: &Target,
        mut document: Value,
        layers: &[Layer],
        snapshot: &Snapshot,
    ) -> Result<Value> {
        if !is_child(target) {
            let inherited = self.inherited_for(target, &document, layers, snapshot)?;
            document["overrides"] = normalize_overrides(&document["overrides"], &inherited)?;
        }
        Ok(document)
    }

    fn validate(resolution: &super::resolve::Resolved, snapshot: &Snapshot) -> Result<()> {
        if resolution.has("unsupported-reasoning") {
            return Err(ConfigError::msg(
                "Unsupported explicit model/reasoning combination",
            ));
        }
        if !snapshot.fence.is_current() {
            return Err(ConfigError::msg(
                "Configuration dependencies changed; retry save",
            ));
        }
        Ok(())
    }

    /// Resolution of the settings a user or project document alone contributes to.
    fn resolve_preferences(
        target: &Target,
        document: &Value,
        layers: &[Layer],
        snapshot: &Snapshot,
    ) -> Result<super::resolve::Resolved> {
        let project = match target {
            Target::Project(_) => Some(snapshot.project_settings(Some(&document["overrides"]))?),
            _ => None,
        };
        let user = match target {
            Target::User => Some(&document["overrides"]),
            _ => overrides_of(layers, "user"),
        };
        snapshot.resolve(Layers {
            user,
            project: project.as_ref(),
            ..Layers::default()
        })
    }

    /// Applies an `AgentMutation` to one scope's document.
    pub async fn save(&self, target: &Target, input: &Value) -> Result<Saved> {
        schema::normalize::<AgentMutation>(input)?;
        if is_child(target) {
            return Err(ConfigError::msg(
                "Child preference editing is not supported",
            ));
        }
        let targets = dependencies(target);
        for target in &targets {
            self.ensure_loaded(target).await?;
        }
        let snapshot = self.snapshot(project_of(target), false).await?;
        let expected = Expected {
            revision: input["expectedRevision"].whole_u64().unwrap_or(0),
            digest: input["expectedDigest"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        };
        let changes = input["changes"].clone();
        let resets: Vec<String> = input["resets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|reset| reset.as_str().map(str::to_owned))
            .collect();
        let (service, edited) = (self.clone(), target.clone());
        let change = change_of(move |document| {
            Box::pin(async move {
                let mut candidate = without_transition(&document);
                let mutation = Mutation {
                    changes: &changes,
                    resets: &resets,
                };
                candidate["overrides"] =
                    apply_mutation(&document["overrides"], mutation, &json!({}), false)
                        .map_err(|error| ConfigError::msg(error.to_string()))?;
                let layers = service.applicable_layers(&targets)?;
                let candidate = service.normalized(&edited, candidate, &layers, &snapshot)?;
                let resolution = if edited.name() == "conversation" {
                    Self::resolve_stored(&snapshot, false, &layers, Some(&candidate))?
                } else {
                    Self::resolve_preferences(&edited, &candidate, &layers, &snapshot)?
                };
                Self::validate(&resolution, &snapshot)?;
                Ok(candidate)
            })
        });
        let saved = self.inner.agents.save(target, expected, change).await?;
        self.refresh_summaries(target);
        Ok(saved)
    }

    /// Recomputes the summaries the change of a document may have moved, in the background.
    fn refresh_summaries(&self, changed: &Target) {
        let ids: Vec<String> = match changed {
            Target::Conversation { id, .. } => vec![id.clone()],
            _ => lock(&self.inner.agent_targets)
                .values()
                .filter_map(|loaded| match loaded {
                    Target::Conversation {
                        id,
                        project_id,
                        child: false,
                    } if changed.id().is_none_or(|changed| changed == project_id) => {
                        Some(id.clone())
                    }
                    _ => None,
                })
                .collect(),
        };
        let service = self.clone();
        tokio::spawn(async move {
            for id in ids {
                if !service.forgotten(&id) {
                    // Display work never fails an acknowledged save.
                    let _ = service.effective(&id).await;
                }
            }
        });
    }

    /// Checks and normalises the first document of a conversation.
    /// What a repaired agent document would resolve to. Repair is no approval, so a project
    /// file that would wait for review shows the view without it.
    pub(super) async fn repair_resolution(
        &self,
        target: &Target,
        path: &str,
        digest: &str,
        candidate: &Value,
    ) -> Result<super::resolve::Resolved> {
        let project = project_of(target);
        self.prepare_resources(project).await?;
        let child = is_child(target);
        let snapshot = self.snapshot(project, child).await?;
        let mut others = match target {
            Target::Conversation { .. } => dependencies(target),
            Target::Project(_) => vec![Target::User],
            Target::User => Vec::new(),
        };
        others.retain(|other| other != target);
        for other in &others {
            self.ensure_loaded(other).await?;
        }
        let mut layers = self.applicable_layers(&others)?;
        layers.push(Layer {
            target: target.clone(),
            path: path.to_owned(),
            generation: 0,
            revision: candidate["revision"].whole_u64().unwrap_or(0),
            digest: digest.to_owned(),
            document: candidate.clone(),
        });
        let user = |layers: &[Layer]| {
            snapshot.resolve(Layers {
                user: overrides_of(layers, "user"),
                ..Layers::default()
            })
        };
        let resolution = if matches!(target, Target::Conversation { .. }) {
            Self::resolve_stored(&snapshot, child, &layers, Some(candidate))?
        } else {
            let project = snapshot.project_settings(overrides_of(&layers, "project"))?;
            snapshot.resolve(Layers {
                user: overrides_of(&layers, "user"),
                project: Some(&project),
                ..Layers::default()
            })?
        };
        if resolution
            .diagnostics
            .iter()
            .any(|issue| issue.code == "unsupported-reasoning")
        {
            return Err(ConfigError::msg("Unsupported model/reasoning combination"));
        }
        if !snapshot.fence.is_current() {
            return Err(ConfigError::msg(
                "Configuration dependencies changed; retry repair preview",
            ));
        }
        if matches!(target, Target::Project(_))
            && self.trust_state(target, path, Some(digest)) != TrustState::Trusted
        {
            return user(&layers);
        }
        Ok(resolution)
    }

    async fn prepare_document(&self, target: &Target, input: &Value) -> Result<Value> {
        use crate::store::Documents;
        let project = project_of(target);
        self.prepare_resources(project).await?;
        let document = self
            .inner
            .agents
            .documents()
            .parse(input, target)
            .map_err(|issues| {
                let detail: Vec<String> = issues
                    .iter()
                    .map(|issue| format!("{} {}", issue.code, issue.pointer))
                    .collect();
                ConfigError::msg(detail.join(", "))
            })?;
        let child = is_child(target);
        let has_overrides = document["overrides"]
            .as_object()
            .is_some_and(|overrides| !overrides.is_empty());
        if child && has_overrides {
            return Err(ConfigError::msg("New child overrides must be empty"));
        }
        let targets: Vec<Target> = dependencies(target)
            .into_iter()
            .filter(|t| t.name() != "conversation")
            .collect();
        for target in &targets {
            self.ensure_loaded(target).await?;
        }
        let layers = self.applicable_layers(&targets)?;
        let snapshot = self.snapshot(project, child).await?;
        let document = self.normalized(target, document, &layers, &snapshot)?;
        let resolution = Self::resolve_stored(&snapshot, child, &layers, Some(&document))?;
        Self::validate(&resolution, &snapshot)?;
        Ok(document)
    }

    /// The first creation of a conversation's document; not a general editor.
    pub async fn create_conversation(
        &self,
        conversation_id: &str,
        input: &Value,
        current: Fence,
    ) -> Result<Saved> {
        if self.forgotten(conversation_id) {
            return Err(ConfigError::msg(
                "Deleted conversation identities cannot be reused in this runtime",
            ));
        }
        if !lock(&self.inner.creating).insert(conversation_id.to_owned()) {
            return Err(ConfigError::msg(
                "Conversation configuration creation is already in progress",
            ));
        }
        let result = async {
            let target = self.target(conversation_id).await?;
            let document = self.prepare_document(&target, input).await?;
            self.track(&target)?;
            if !current.is_current() {
                return Err(ConfigError::msg(
                    "Creation dependencies changed; retry launch",
                ));
            }
            lock(&self.inner.guards).insert(conversation_id.to_owned(), current.clone());
            let saved = self
                .inner
                .agents
                .create(&target, without_transition(&document))
                .await;
            lock(&self.inner.guards).remove(conversation_id);
            if saved.is_ok() {
                self.refresh_summaries(&target);
            }
            saved
        }
        .await;
        lock(&self.inner.creating).remove(conversation_id);
        result
    }

    /// Commits a profile switch: snapshot and choices in one file generation.
    pub async fn commit_profile(
        &self,
        conversation_id: &str,
        expected: Expected,
        applied: Value,
        choices: Value,
        current: Fence,
    ) -> Result<Saved> {
        let target = self.target(conversation_id).await?;
        if is_child(&target) {
            return Err(ConfigError::msg(
                "Child profile transitions are unsupported",
            ));
        }
        self.ensure_loaded(&target).await?;
        let (service, edited) = (self.clone(), target.clone());
        let id = conversation_id.to_owned();
        let change = change_of(move |document| {
            Box::pin(async move {
                if document.get("appliedProfile").is_none() {
                    return Err(ConfigError::Unavailable);
                }
                if !current.is_current() {
                    return Err(ConfigError::msg("Transition dependencies changed"));
                }
                lock(&service.inner.guards).insert(id, current);
                let mut next = without_transition(&document);
                if let Some(choices) = choices.as_object() {
                    for (key, value) in choices {
                        next["overrides"][key.as_str()] = value.clone();
                    }
                }
                next["appliedProfile"] = applied;
                service.prepare_document(&edited, &next).await
            })
        });
        let saved = self.inner.agents.save(&target, expected, change).await;
        lock(&self.inner.guards).remove(conversation_id);
        let saved = saved?;
        self.refresh_summaries(&target);
        Ok(saved)
    }

    /// `instructions` and `systemPrompt`, each `null` when absent.
    pub async fn context(&self, conversation_id: &str) -> Result<Option<Value>> {
        let target = self.target(conversation_id).await?;
        self.ensure_loaded(&target).await?;
        Ok(self.peek_context(&target))
    }

    /// [`AgentService::context`] from memory.
    pub fn peek_context(&self, target: &Target) -> Option<Value> {
        let health = self.inner.agents.peek(target)?;
        let document = &health.loaded()?.document;
        document.get("appliedProfile")?;
        let context = &document["context"];
        Some(json!({
            "instructions": context["instructions"],
            "systemPrompt": context["systemPrompt"],
        }))
    }

    /// Edits the context; `null` deletes a field. It is not a merge layer.
    pub async fn configure_context(&self, conversation_id: &str, patch: &Value) -> Result<()> {
        const KEYS: [&str; 2] = ["instructions", "systemPrompt"];
        let invalid = || ConfigError::msg("Invalid conversation context");
        let fields = patch.as_object().ok_or_else(invalid)?;
        if fields.keys().any(|key| !KEYS.contains(&key.as_str())) {
            return Err(invalid());
        }
        let present: Map<String, Value> = fields
            .iter()
            .filter(|(_, value)| !value.is_null())
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        schema::normalize::<ConversationAgentContext>(&present.into())?;
        let target = self.target(conversation_id).await?;
        let health = self.ensure_loaded(&target).await?;
        let loaded = health.loaded().ok_or(ConfigError::Unavailable)?;
        let expected = Expected {
            revision: loaded.revision,
            digest: loaded.digest.clone(),
        };
        let fields = fields.clone();
        let change = change_of(move |document| {
            Box::pin(async move {
                if document.get("appliedProfile").is_none() {
                    return Err(ConfigError::Unavailable);
                }
                let mut context = document["context"].as_object().cloned().unwrap_or_default();
                for key in KEYS {
                    match fields.get(key) {
                        Some(Value::Null) => {
                            context.shift_remove(key);
                        }
                        Some(value) => {
                            context.insert(key.to_owned(), value.clone());
                        }
                        None => {}
                    }
                }
                let mut candidate = without_transition(&document);
                match candidate.as_object_mut() {
                    Some(object) if context.is_empty() => {
                        object.shift_remove("context");
                    }
                    _ => candidate["context"] = context.into(),
                }
                Ok(candidate)
            })
        });
        self.inner.agents.save(&target, expected, change).await?;
        emit(
            &self.inner.listeners,
            &ServiceEvent::Changed(Domain::Agent, target),
        );
        Ok(())
    }

    // Creation preferences.

    pub async fn load_creation(&self, target: &Target) -> Result<Health> {
        use crate::store::Documents;
        let path = self.inner.creation.documents().path(target)?;
        lock(&self.inner.creation_targets).insert(path, target.clone());
        self.inner.creation.ensure_loaded(target).await
    }

    pub async fn reload_creation(
        &self,
        target: &Target,
        keep: bool,
    ) -> Result<crate::store::KeptReload> {
        self.invalidate_resources();
        self.load_creation(target).await?;
        let result = if keep {
            self.inner
                .creation
                .reload_keeping_loaded(target, None)
                .await?
        } else {
            crate::store::KeptReload {
                health: self.inner.creation.reload(target).await?,
                rejected: Vec::new(),
                concerns: Vec::new(),
            }
        };
        emit(
            &self.inner.listeners,
            &ServiceEvent::Changed(Domain::ConversationDefaults, target.clone()),
        );
        Ok(result)
    }

    /// Diagnostics of the creation preferences as they are on disk; activates nothing.
    pub async fn inspect_creation(&self, target: &Target) -> Result<Vec<Value>> {
        use crate::store::Documents;
        self.load_creation(target).await?;
        let issues = self.inner.creation.inspect(target, None).await?;
        let path = self.inner.creation.documents().path(target)?;
        Ok(super::documents::issue_diagnostics(
            target,
            "conversation-defaults",
            &path,
            &issues,
            None,
        ))
    }

    pub(crate) fn creation_path(&self, target: &Target) -> Result<PathBuf> {
        use crate::store::Documents;
        self.inner.creation.documents().path(target)
    }

    pub(crate) fn agent_path(&self, target: &Target) -> Result<PathBuf> {
        use crate::store::Documents;
        self.inner.agents.documents().path(target)
    }

    fn builtin_creation() -> Map<String, Value> {
        let mut defaults = Map::new();
        defaults.insert("defaultAgentProfile".into(), "coding".into());
        defaults.insert("scopedModels".into(), json!([]));
        defaults
    }

    fn assign(target: &mut Map<String, Value>, source: &Value) {
        for (key, value) in source.as_object().into_iter().flatten() {
            target.insert(key.clone(), value.clone());
        }
    }

    /// The effective creation preferences of the user or a project.
    pub async fn creation_preferences(&self, project_id: Option<&str>) -> Result<Value> {
        let mut targets = vec![Target::User];
        targets.extend(project_id.map(|id| Target::Project(id.to_owned())));
        let mut diagnostics = Vec::new();
        let mut states = Vec::new();
        for target in &targets {
            let state = self.load_creation(target).await?;
            diagnostics.extend(health_diagnostics(target, "conversation-defaults", &state));
            states.push(state);
        }
        if states[0].loaded().is_none() {
            return Ok(json!({"status": "unavailable", "diagnostics": diagnostics}));
        }
        let mut overrides = Self::builtin_creation();
        for state in states.iter().filter_map(Health::loaded) {
            Self::assign(&mut overrides, &state.document["overrides"]);
        }
        Ok(json!({"status": "available", "overrides": overrides, "diagnostics": diagnostics}))
    }

    pub async fn capture_creation_preferences(&self, project_id: &str) -> Result<(Value, Fence)> {
        let targets = [Target::User, Target::Project(project_id.to_owned())];
        for target in &targets {
            self.load_creation(target).await?;
        }
        let fence = self.inner.creation.fence(&targets, true)?;
        Ok((self.creation_preferences(Some(project_id)).await?, fence))
    }

    pub async fn inherited_creation_preferences(&self, target: &Target) -> Result<Value> {
        let mut inherited = Self::builtin_creation();
        if matches!(target, Target::Project(_)) {
            let user = self.load_creation(&Target::User).await?;
            let user = user.loaded().ok_or(ConfigError::Unavailable)?;
            Self::assign(&mut inherited, &user.document["overrides"]);
        }
        Ok(inherited.into())
    }

    /// `input` is `{expectedRevision, expectedDigest, changes, resets}`.
    pub async fn save_creation(&self, target: &Target, input: &Value) -> Result<Saved> {
        const FIELDS: [&str; 4] = ["expectedRevision", "expectedDigest", "changes", "resets"];
        let known = input
            .as_object()
            .is_some_and(|o| o.keys().all(|key| FIELDS.contains(&key.as_str())));
        if !known {
            return Err(ConfigError::msg("Unknown creation mutation property"));
        }
        let changes = schema::normalize::<ConversationDefaults>(&json!({
            "schemaVersion": 1, "revision": 0, "overrides": input["changes"],
        }))?["overrides"]
            .clone();
        let mut keys: Vec<String> = Vec::new();
        for reset in input["resets"].as_array().into_iter().flatten() {
            let key = match reset.as_str() {
                Some("/overrides/defaultAgentProfile") => "defaultAgentProfile",
                Some("/overrides/scopedModels") => "scopedModels",
                _ => {
                    return Err(ConfigError::msg("Unsupported creation preference reset"));
                }
            };
            if keys.iter().any(|k| k == key) || changes.get(key).is_some() {
                return Err(ConfigError::msg("Overlapping creation mutations"));
            }
            keys.push(key.to_owned());
        }
        let expected = Expected {
            revision: input["expectedRevision"].whole_u64().unwrap_or(0),
            digest: input["expectedDigest"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        };
        self.load_creation(target).await?;
        let inherited = self.inherited_creation_preferences(target).await?;
        let change = change_of(move |mut document| {
            Box::pin(async move {
                let mut overrides = document["overrides"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                Self::assign(&mut overrides, &changes);
                for key in &keys {
                    overrides.shift_remove(key);
                }
                document["overrides"] = normalize_creation_overrides(&overrides.into(), &inherited);
                Ok(document)
            })
        });
        let saved = self.inner.creation.save(target, expected, change).await?;
        emit(
            &self.inner.listeners,
            &ServiceEvent::Changed(Domain::ConversationDefaults, target.clone()),
        );
        Ok(saved)
    }

    /// Diagnostics of everything loaded so far.
    /// The path of a conversation's own `agent.json`, for diagnostics.
    pub fn conversation_document(&self, conversation_id: &str) -> Result<String> {
        let directory = self
            .inner
            .files
            .paths
            .conversation_config_dir(conversation_id)?;
        Ok(directory.join("agent.json").to_string_lossy().into_owned())
    }

    pub(super) fn document_path(&self, target: &Target) -> Result<String> {
        use crate::store::Documents;
        let path = self.inner.agents.documents().path(target)?;
        Ok(path.to_string_lossy().into_owned())
    }

    pub fn health(&self) -> Vec<Value> {
        let mut diagnostics = Vec::new();
        for target in lock(&self.inner.agent_targets).values() {
            if let Some(state) = self.inner.agents.peek(target) {
                diagnostics.extend(health_diagnostics(target, "agent", &state));
            }
        }
        for target in lock(&self.inner.creation_targets).values() {
            if let Some(state) = self.inner.creation.peek(target) {
                diagnostics.extend(health_diagnostics(target, "conversation-defaults", &state));
            }
        }
        diagnostics.extend(self.inner.profiles.health());
        diagnostics
    }

    /// The digest of the bytes a candidate would be written as.
    pub fn candidate_digest(candidate: &Value) -> String {
        let text = nerve_compat::json::stringify_pretty(candidate).unwrap_or_default();
        digest_bytes(format!("{text}\n").as_bytes())
    }

    /// Looks up a profile for a lead.
    pub async fn lead_profile(&self, name: &str, project_id: &str) -> Result<Lookup> {
        self.inner.profiles.get(name, Some(project_id), false).await
    }
}

#[cfg(test)]
#[path = "tests/service.rs"]
mod tests;
