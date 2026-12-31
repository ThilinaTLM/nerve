//! One index and one queue per project; only bounded conversation overlays swap.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use indexmap::IndexMap;
use nerve_contracts::{
    CompletionChanged, CompletionItem, CompletionItemScoreFactors, CompletionScope,
    CompletionSearchParams, CompletionSearchResult, CompletionSelectParams,
    CompletionSelectParamsAction, CompletionSelectResult, CompletionSourceState,
    CompletionSourceStateAction, CompletionSourceStateStatus,
};
use nerve_files::search::{SearchIndex, SearchItem, SearchUpdate};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::document::{CompletionProvider, Document, ProviderScope, Snapshot};
use super::ranking::{rank_groups, usage_id};
use super::seeds::{StateSeed, index_error, retrieve, seed_ids, state_seeds};
use super::source_state::public_state;
use super::usage::{Clock, UsageStore};
use super::{is_unsafe_query, parse_completion_intent};
use crate::ServiceError;
use crate::ports::Notices;

type Status = CompletionSourceStateStatus;

const MAX_PROJECT_DOCUMENTS: usize = 1_000_000;
const MAX_PROJECT_UNITS: usize = 64 * 1024 * 1024;
const MAX_OVERLAY_DOCUMENTS: usize = 10_000;
const MAX_OVERLAY_UNITS: usize = 4 * 1024 * 1024;
const MAX_LOADS: usize = 32;
const MAX_QUERIES: u32 = 32;
const MAX_ISSUED: usize = 128;
const MEMORY_LOAD_GRACE: std::time::Duration = std::time::Duration::from_millis(5);
const GLOBAL: u64 = 0;

/// Which conversations and projects exist.
pub trait ConversationProjects: Send + Sync {
    fn project_of(&self, conversation_id: &str) -> Result<String, ServiceError>;
    /// Fails for an unknown project.
    fn check_project(&self, project_id: &str) -> Result<(), ServiceError>;
}

pub struct CompletionDependencies {
    /// The Nerve home, for the usage history.
    pub home: std::path::PathBuf,
    pub providers: Vec<Arc<dyn CompletionProvider>>,
    pub conversations: Arc<dyn ConversationProjects>,
    pub notices: Arc<dyn Notices>,
    pub max_projects: usize,
    pub max_contexts_per_project: usize,
    /// Milliseconds since the epoch; `None` is the system clock.
    pub now: Option<Arc<dyn Fn() -> u64 + Send + Sync>>,
}

impl CompletionDependencies {
    pub fn new(
        home: std::path::PathBuf,
        providers: Vec<Arc<dyn CompletionProvider>>,
        conversations: Arc<dyn ConversationProjects>,
        notices: Arc<dyn Notices>,
    ) -> Self {
        Self {
            home,
            providers,
            conversations,
            notices,
            max_projects: 8,
            max_contexts_per_project: 8,
            now: None,
        }
    }
}

/// What made sources stale. `project_id` of `None` means every project.
#[derive(Clone, Debug)]
pub enum Cause {
    /// `filesystem.project.changed`; `uncertain` is a poll that cannot tell what changed.
    FilesChanged {
        project_id: Option<String>,
        uncertain: bool,
    },
    /// `git.workspace.changed`: also a branch switch or a new worktree.
    RepositoriesChanged {
        project_id: Option<String>,
    },
    PullRequestsChanged {
        project_id: Option<String>,
    },
    IssuesChanged {
        project_id: Option<String>,
    },
    /// Any launch change except output.
    LaunchesChanged {
        project_id: Option<String>,
    },
    LaunchDefinitionsChanged {
        project_id: Option<String>,
    },
    SettingsChanged {
        project_id: Option<String>,
    },
    /// Providers or their credentials changed.
    ProvidersChanged,
    /// Agent configuration of a project or conversation; both `None` for the user's.
    AgentConfigurationChanged {
        project_id: Option<String>,
        conversation_id: Option<String>,
    },
    /// A child of this conversation changed; `None` when any conversation was deleted.
    SubagentsChanged(Option<CompletionScope>),
}

struct Invalidation {
    sources: &'static [&'static str],
    project_id: Option<String>,
    conversation_id: Option<String>,
    uncertain: bool,
}

impl Cause {
    fn invalidation(self) -> Invalidation {
        const CAPABILITIES: &[&str] = &["skills", "tools", "profiles"];
        let mut conversation_id = None;
        let mut uncertain = false;
        let (sources, project_id): (&'static [&'static str], _) = match self {
            Self::FilesChanged {
                project_id,
                uncertain: poll,
            } => {
                uncertain = poll;
                (CAPABILITIES, project_id)
            }
            Self::RepositoriesChanged { project_id } => (&["repositories"], project_id),
            Self::PullRequestsChanged { project_id } => (&["pull_requests"], project_id),
            Self::IssuesChanged { project_id } => (&["issues"], project_id),
            Self::LaunchesChanged { project_id } => (&["launches"], project_id),
            Self::LaunchDefinitionsChanged { project_id } => (&["launch_definitions"], project_id),
            Self::SettingsChanged { project_id } => (CAPABILITIES, project_id),
            Self::ProvidersChanged => (&["tools", "profiles"], None),
            Self::AgentConfigurationChanged {
                project_id,
                conversation_id: conversation,
            } => {
                conversation_id = conversation;
                (CAPABILITIES, project_id)
            }
            Self::SubagentsChanged(scope) => match scope {
                Some(scope) => {
                    conversation_id = scope.conversation_id;
                    (&["subagents"], Some(scope.project_id))
                }
                None => (&["subagents"], None),
            },
        };
        Invalidation {
            sources,
            project_id,
            conversation_id,
            uncertain,
        }
    }
}

struct Source {
    provider: usize,
    status: Status,
    refreshing: bool,
    reason: Option<String>,
    action: Option<CompletionSourceStateAction>,
    updated_at: Option<f64>,
    generation: u64,
    /// Hard invalidations supersede data; uncertain polls preserve active work.
    hard_generation: u64,
    completed_generation: u64,
    uncertainty: u64,
    expires_at: u64,
    pending: Option<(u64, watch::Receiver<()>)>,
    ids: HashSet<String>,
    units: usize,
    count: usize,
}

impl Source {
    fn new(provider: usize) -> Self {
        Self {
            provider,
            status: Status::Loading,
            refreshing: false,
            reason: None,
            action: None,
            updated_at: None,
            generation: 0,
            hard_generation: 0,
            completed_generation: 0,
            uncertainty: 0,
            expires_at: 0,
            pending: None,
            ids: HashSet::new(),
            units: 0,
            count: 0,
        }
    }

    /// A failed read has no reliable diagnosis; an earlier failure's hint is dropped.
    fn fail(&mut self) {
        self.status = if self.count > 0 {
            Status::Stale
        } else {
            Status::Unavailable
        };
        self.refreshing = false;
        self.reason = None;
        self.action = None;
    }
}

struct Cache {
    /// Tells a cache from a later one of the same conversation.
    serial: u64,
    scope: CompletionScope,
    documents: IndexMap<String, Arc<Document>>,
    sources: Vec<Source>,
    issued: IndexMap<String, (Arc<Document>, usize)>,
    state_seeds: HashMap<usize, Vec<StateSeed>>,
    version: u64,
    active: u32,
}

impl Cache {
    fn source(&mut self, provider: usize) -> Option<&mut Source> {
        self.sources
            .iter_mut()
            .find(|source| source.provider == provider)
    }
}

struct Data {
    retired: bool,
    active: u32,
    revision: u32,
    units: usize,
    count: usize,
    global: Cache,
    /// Least recently used first.
    contexts: Vec<Cache>,
}

impl Data {
    fn cache(&mut self, serial: u64) -> Option<&mut Cache> {
        if self.retired {
            None
        } else if serial == GLOBAL {
            Some(&mut self.global)
        } else {
            self.contexts
                .iter_mut()
                .find(|cache| cache.serial == serial)
        }
    }

    fn has_demand(&mut self, serial: u64) -> bool {
        if serial == GLOBAL {
            self.active > 0
        } else {
            self.cache(serial).is_some_and(|cache| cache.active > 0)
        }
    }

    fn changes(&self, serial: u64) -> Vec<CompletionChanged> {
        self.contexts
            .iter()
            .filter(|cache| serial == GLOBAL || cache.serial == serial)
            .map(|cache| CompletionChanged {
                project_id: cache.scope.project_id.clone(),
                conversation_id: cache.scope.conversation_id.clone(),
                revision: u64::from(self.revision),
            })
            .collect()
    }
}

/// The conversation overlay that is installed in the index.
#[derive(Default)]
struct Overlay {
    active: Option<u64>,
    installed: HashMap<String, String>,
    version: u64,
}

struct Project {
    id: String,
    index: SearchIndex,
    queue: tokio::sync::Mutex<Overlay>,
    data: Mutex<Data>,
}

impl Project {
    fn data(&self) -> MutexGuard<'_, Data> {
        self.data.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Default)]
struct Projects {
    /// Least recently used first.
    open: Vec<Arc<Project>>,
    retiring: Vec<JoinHandle<()>>,
    closed: bool,
}

struct Inner {
    providers: Vec<Arc<dyn CompletionProvider>>,
    conversations: Arc<dyn ConversationProjects>,
    usage: UsageStore,
    notices: Arc<dyn Notices>,
    now: Clock,
    capacity: usize,
    context_capacity: usize,
    projects: Mutex<Projects>,
    loads: AtomicUsize,
    serials: AtomicU64,
    runtime: tokio::runtime::Handle,
}

#[derive(Clone)]
pub struct CompletionService {
    inner: Arc<Inner>,
}

/// Holds the demand of one request on its project and conversation.
struct Acquired {
    project: Arc<Project>,
    context: u64,
}

impl Drop for Acquired {
    fn drop(&mut self) {
        let mut data = self.project.data();
        data.active -= 1;
        if let Some(cache) = data.cache(self.context) {
            cache.active -= 1;
        }
    }
}

fn retired_context() -> ServiceError {
    ServiceError::internal("Completion conversation cache retired")
}

fn version_mismatch() -> ServiceError {
    ServiceError::new(
        409,
        "COMPLETION_VERSION_MISMATCH",
        "Suggestion expired or changed; search again",
    )
}

fn in_scope(scope: &CompletionScope, document: &Document) -> bool {
    document.project_id == scope.project_id
        && document
            .conversation_id
            .as_ref()
            .is_none_or(|id| Some(id) == scope.conversation_id.as_ref())
}

fn system_clock() -> Clock {
    Arc::new(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as u64)
    })
}

impl CompletionService {
    /// Must be called inside a tokio runtime; source loads run on it.
    pub fn new(deps: CompletionDependencies) -> Result<Self, ServiceError> {
        let mut ids = HashSet::new();
        if deps.max_projects == 0
            || deps.max_contexts_per_project == 0
            || !deps.providers.iter().all(|p| ids.insert(p.id()))
        {
            return Err(ServiceError::internal(
                "Invalid completion cache/provider bounds",
            ));
        }
        let now = deps.now.unwrap_or_else(system_clock);
        Ok(Self {
            inner: Arc::new(Inner {
                providers: deps.providers,
                conversations: deps.conversations,
                usage: UsageStore::new(deps.home, now.clone()),
                notices: deps.notices,
                now,
                capacity: deps.max_projects,
                context_capacity: deps.max_contexts_per_project,
                projects: Mutex::new(Projects::default()),
                loads: AtomicUsize::new(0),
                serials: AtomicU64::new(GLOBAL + 1),
                runtime: tokio::runtime::Handle::current(),
            }),
        })
    }

    pub async fn search(
        &self,
        request: CompletionSearchParams,
    ) -> Result<CompletionSearchResult, ServiceError> {
        let service = self.clone();
        self.detached(async move { service.run_search(request).await })
            .await
    }

    /// Rejects an unknown project and a conversation of another project.
    fn authorize(&self, scope: &CompletionScope) -> Result<(), ServiceError> {
        let conversations = &self.inner.conversations;
        conversations.check_project(&scope.project_id)?;
        if let Some(id) = &scope.conversation_id
            && conversations.project_of(id)? != scope.project_id
        {
            return Err(ServiceError::internal(
                "Conversation belongs to another project",
            ));
        }
        Ok(())
    }

    /// Runs to the end even if the caller goes away: an index write and the revision
    /// recorded for it must not be torn apart.
    async fn detached<T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T, ServiceError>> + Send + 'static,
    ) -> Result<T, ServiceError> {
        self.inner
            .runtime
            .spawn(work)
            .await
            .map_err(|error| ServiceError::internal(error.to_string()))?
    }

    async fn run_search(
        &self,
        request: CompletionSearchParams,
    ) -> Result<CompletionSearchResult, ServiceError> {
        let scope = CompletionScope {
            project_id: request.project_id,
            conversation_id: request.conversation_id,
        };
        self.authorize(&scope)?;
        let (text, kinds) = parse_completion_intent(&request.q);
        if is_unsafe_query(&text) {
            return Ok(CompletionSearchResult {
                revision: 0,
                items: Vec::new(),
                sources: Vec::new(),
                groups: None,
            });
        }
        let acquired = self.acquire(&scope)?;
        let (project, context) = (&acquired.project, acquired.context);
        let waits: Vec<_> = self
            .targets(context)
            .filter(|&(serial, provider)| self.start(project, serial, provider, false))
            .collect();
        futures::future::join_all(
            waits
                .into_iter()
                .map(|(serial, provider)| settled(project, serial, provider)),
        )
        .await;
        let usage = self.inner.usage.scores(&project.id).await;
        // In the old server a reload from memory finished before the results were read.
        let local = self
            .targets(context)
            .filter(|&(_, provider)| !self.inner.providers[provider].remote())
            .map(|(serial, provider)| settled(project, serial, provider));
        let local = futures::future::join_all(local);
        let _ = tokio::time::timeout(MEMORY_LOAD_GRACE, local).await;
        // The overlay and all index reads stay inside one turn of the project queue.
        let mut overlay = self.turn(project).await?;
        activate(project, &mut overlay, context).await?;
        let (seeds, revision) = {
            let mut data = project.data();
            let data = &mut *data;
            let cache = data
                .contexts
                .iter()
                .find(|cache| cache.serial == context)
                .ok_or_else(retired_context)?;
            let global = &data.global;
            let state = global
                .state_seeds
                .values()
                .chain(cache.state_seeds.values())
                .flatten()
                .cloned()
                .collect();
            let lookup = |id: &str| {
                cache
                    .documents
                    .get(id)
                    .or_else(|| global.documents.get(id))
                    .map(Arc::as_ref)
                    .filter(|document| in_scope(&cache.scope, document))
            };
            (seed_ids(&usage, state, lookup, kinds), data.revision)
        };
        let matches = retrieve(&project.index, &text, kinds, seeds, revision).await?;
        let mut data = project.data();
        let data = &mut *data;
        let cache = data
            .contexts
            .iter_mut()
            .find(|cache| cache.serial == context)
            .ok_or_else(retired_context)?;
        let candidates = items(cache, &data.global, &matches)?;
        let limit = usize::try_from(request.limit).unwrap_or(usize::MAX);
        let (items, groups) = rank_groups(candidates, &usage, &text, kinds.is_some(), limit);
        for item in &items {
            let Some(id) = &item.document_id else {
                continue;
            };
            let Some(document) = cache
                .documents
                .get(id)
                .or_else(|| data.global.documents.get(id))
            else {
                continue;
            };
            let owner = self.owner(cache, &data.global, id);
            let Some(owner) = owner else {
                continue;
            };
            let entry = (document.clone(), owner);
            cache.issued.shift_remove(id);
            cache.issued.insert(id.clone(), entry);
            while cache.issued.len() > MAX_ISSUED {
                cache.issued.shift_remove_index(0);
            }
        }
        Ok(CompletionSearchResult {
            revision: u64::from(revision),
            items,
            sources: self.states(&data.global, cache),
            groups: Some(groups),
        })
    }

    pub async fn select(
        &self,
        request: CompletionSelectParams,
    ) -> Result<CompletionSelectResult, ServiceError> {
        let service = self.clone();
        self.detached(async move { service.run_select(request).await })
            .await
    }

    async fn run_select(
        &self,
        request: CompletionSelectParams,
    ) -> Result<CompletionSelectResult, ServiceError> {
        let scope = CompletionScope {
            project_id: request.project_id,
            conversation_id: request.conversation_id,
        };
        self.authorize(&scope)?;
        let acquired = self.acquire(&scope)?;
        let (project, context) = (&acquired.project, acquired.context);
        // Issued results stay scoped regardless of the active conversation overlay.
        let (known, provider_index, scope) = {
            let mut data = project.data();
            let cache = data.cache(context).ok_or_else(retired_context)?;
            let (document, provider) = cache
                .issued
                .get(&request.document_id)
                .filter(|(document, _)| document.version == request.expected_version)
                .ok_or_else(version_mismatch)?;
            (document.clone(), *provider, cache.scope.clone())
        };
        let provider = &self.inner.providers[provider_index];
        let current = if provider.access_sensitive() || known.set_enabled.is_some() {
            provider
                .load(&scope)
                .await?
                .documents
                .into_iter()
                .find(|document| document.id == request.document_id)
                .map(Arc::new)
        } else {
            Some(known)
        };
        let current = current
            .filter(|current| {
                in_scope(&scope, current) && current.version == request.expected_version
            })
            .ok_or_else(version_mismatch)?;
        let item = current.item.clone();
        if current.kind != item.kind {
            return Err(version_mismatch());
        }
        let disable = request.action == CompletionSelectParamsAction::Disable;
        let can_disable = item.can_disable == Some(true);
        if item.available == Some(false) && !(disable && can_disable) {
            return Err(ServiceError::internal(
                item.unavailable_reason
                    .unwrap_or_else(|| "Completion is unavailable".to_owned()),
            ));
        }
        let enable = !disable && item.enabled == Some(false);
        let toggle = current.set_enabled.as_ref();
        if disable {
            let Some(toggle) = toggle.filter(|_| can_disable) else {
                return Err(ServiceError::internal("Completion cannot be disabled"));
            };
            toggle(false).await?;
        } else if enable {
            let Some(toggle) = toggle else {
                return Err(ServiceError::internal("Completion cannot be enabled"));
            };
            toggle(true).await?;
        }
        let serial = if provider.scope() == ProviderScope::Conversation {
            context
        } else {
            GLOBAL
        };
        let toggled = toggle.is_some() && (disable || enable);
        if toggled {
            if self.start(project, serial, provider_index, true) {
                settled(project, serial, provider_index).await;
            }
            let updated = project
                .data()
                .cache(serial)
                .and_then(|cache| cache.documents.get(&current.id).cloned())
                .map(|document| document.item.clone());
            let confirmed = updated.is_some_and(|updated| {
                !(!disable && updated.available == Some(false)) && updated.enabled == Some(!disable)
            });
            if !confirmed {
                return Err(ServiceError::internal(
                    "Completion configuration did not become available; refresh settings",
                ));
            }
        }
        let selected = {
            let mut data = project.data();
            let selected = data
                .cache(serial)
                .and_then(|cache| cache.documents.get(&current.id).cloned())
                .unwrap_or(current);
            if let Some(cache) = data.cache(context) {
                cache
                    .issued
                    .insert(selected.id.clone(), (selected.clone(), provider_index));
            }
            selected
        };
        if !disable {
            let id = usage_id(selected.kind.as_str(), &selected.id);
            self.inner.usage.record(&project.id, &id).await;
        }
        let mut item = selected.item.clone();
        item.document_id = Some(selected.id.clone());
        item.version = Some(selected.version.clone());
        Ok(CompletionSelectResult { item })
    }

    /// Marks sources stale without waiting. A search that starts afterwards sees it.
    pub fn invalidate(&self, cause: Cause) {
        let cause = cause.invalidation();
        let projects = {
            let projects = self.projects();
            if projects.closed {
                return;
            }
            projects.open.clone()
        };
        for (index, provider) in self.inner.providers.iter().enumerate() {
            if !cause.sources.contains(&provider.id()) {
                continue;
            }
            for project in &projects {
                if cause
                    .project_id
                    .as_ref()
                    .is_some_and(|id| *id != project.id)
                {
                    continue;
                }
                let serials: Vec<u64> = if provider.scope() == ProviderScope::Conversation {
                    project
                        .data()
                        .contexts
                        .iter()
                        .filter(|cache| {
                            cause.conversation_id.is_none()
                                || cause.conversation_id == cache.scope.conversation_id
                        })
                        .map(|cache| cache.serial)
                        .collect()
                } else {
                    vec![GLOBAL]
                };
                for serial in serials {
                    self.invalidate_cache(project, serial, index, cause.uncertain);
                }
            }
        }
    }

    fn invalidate_cache(&self, project: &Arc<Project>, serial: u64, index: usize, uncertain: bool) {
        let sensitive = self.inner.providers[index].access_sensitive();
        let (changes, restart, stale_global) = {
            let mut data = project.data();
            let demand = data.has_demand(serial);
            let Some(cache) = data.cache(serial) else {
                return;
            };
            let Some(source) = cache.source(index) else {
                return;
            };
            source.expires_at = 0;
            if uncertain {
                // Active work and eligibility are preserved.
                source.uncertainty += 1;
                source.status = Status::Stale;
                let restart = demand && source.pending.is_none();
                (data.changes(serial), restart, Vec::new())
            } else {
                source.generation += 1;
                source.hard_generation = source.generation;
                let mut removed = Vec::new();
                let (units, count) = (source.units, source.count);
                if sensitive && !source.ids.is_empty() {
                    source.units = 0;
                    source.count = 0;
                    removed = source.ids.iter().cloned().collect();
                    if serial != GLOBAL {
                        source.ids.clear();
                    }
                }
                let mut changes = Vec::new();
                if !removed.is_empty() {
                    for id in &removed {
                        cache.documents.shift_remove(id);
                    }
                    cache.state_seeds.remove(&index);
                    cache.version += 1;
                    data.units -= units;
                    data.count -= count;
                    changes = data.changes(serial);
                }
                if serial != GLOBAL {
                    removed.clear();
                }
                (changes, true, removed)
            }
        };
        self.publish(changes);
        if !stale_global.is_empty() {
            let project = project.clone();
            self.inner.runtime.spawn(async move {
                let _turn = project.queue.lock().await;
                if project.data().retired {
                    return;
                }
                // The ids stay recorded until the removal succeeds.
                let update = SearchUpdate {
                    upsert: Vec::new(),
                    remove: stale_global.clone(),
                };
                if let Ok(revision) = project.index.update(update).await {
                    let mut data = project.data();
                    data.revision = revision;
                    if let Some(source) = data.global.source(index) {
                        source.ids.retain(|id| !stale_global.contains(id));
                    }
                }
            });
        }
        if restart {
            self.start(project, serial, index, true);
        }
    }

    /// Drops everything about a deleted project.
    pub async fn dispose_project(&self, project_id: &str) {
        let retired = {
            let mut projects = self.projects();
            let at = projects.open.iter().position(|p| p.id == project_id);
            at.map(|at| projects.open.remove(at))
        };
        if let Some(project) = retired {
            retire(project).await;
        }
    }

    pub async fn close(&self) {
        let (open, retiring) = {
            let mut projects = self.projects();
            projects.closed = true;
            (
                std::mem::take(&mut projects.open),
                std::mem::take(&mut projects.retiring),
            )
        };
        futures::future::join_all(open.into_iter().map(retire)).await;
        futures::future::join_all(retiring).await;
    }

    fn projects(&self) -> MutexGuard<'_, Projects> {
        self.inner
            .projects
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn serial(&self) -> u64 {
        self.inner.serials.fetch_add(1, Ordering::Relaxed)
    }

    fn new_cache(&self, serial: u64, scope: CompletionScope, kind: ProviderScope) -> Cache {
        Cache {
            serial,
            scope,
            documents: IndexMap::new(),
            sources: self
                .inner
                .providers
                .iter()
                .enumerate()
                .filter(|(_, provider)| provider.scope() == kind)
                .map(|(index, _)| Source::new(index))
                .collect(),
            issued: IndexMap::new(),
            state_seeds: HashMap::new(),
            version: 0,
            active: 0,
        }
    }

    /// `(cache, provider)` of everything a request of this conversation reads.
    fn targets(&self, context: u64) -> impl Iterator<Item = (u64, usize)> + '_ {
        [
            (GLOBAL, ProviderScope::Project),
            (context, ProviderScope::Conversation),
        ]
        .into_iter()
        .flat_map(move |(serial, kind)| {
            self.inner
                .providers
                .iter()
                .enumerate()
                .filter(move |(_, provider)| provider.scope() == kind)
                .map(move |(index, _)| (serial, index))
        })
    }

    fn acquire(&self, scope: &CompletionScope) -> Result<Acquired, ServiceError> {
        let mut projects = self.projects();
        if projects.closed {
            return Err(ServiceError::internal("Completion service is closed"));
        }
        let project = match projects.open.iter().position(|p| p.id == scope.project_id) {
            Some(at) => projects.open.remove(at),
            None => {
                if projects.open.len() >= self.inner.capacity {
                    let idle = projects
                        .open
                        .iter()
                        .position(|p| p.data().active == 0)
                        .ok_or_else(|| {
                            ServiceError::internal("Completion project capacity reached")
                        })?;
                    let idle = projects.open.remove(idle);
                    projects.retiring.retain(|task| !task.is_finished());
                    projects
                        .retiring
                        .push(self.inner.runtime.spawn(retire(idle)));
                }
                let global = CompletionScope {
                    project_id: scope.project_id.clone(),
                    conversation_id: None,
                };
                Arc::new(Project {
                    id: scope.project_id.clone(),
                    index: SearchIndex::new(),
                    queue: tokio::sync::Mutex::default(),
                    data: Mutex::new(Data {
                        retired: false,
                        active: 0,
                        revision: 0,
                        units: 0,
                        count: 0,
                        global: self.new_cache(GLOBAL, global, ProviderScope::Project),
                        contexts: Vec::new(),
                    }),
                })
            }
        };
        projects.open.push(project.clone());
        let mut data = project.data();
        if data.active >= MAX_QUERIES {
            return Err(ServiceError::internal("Too many completion queries"));
        }
        let at = data
            .contexts
            .iter()
            .position(|cache| cache.scope.conversation_id == scope.conversation_id);
        let mut cache = match at {
            Some(at) => data.contexts.remove(at),
            None => {
                if data.contexts.len() >= self.inner.context_capacity {
                    let idle = data
                        .contexts
                        .iter()
                        .position(|cache| cache.active == 0)
                        .ok_or_else(|| {
                            ServiceError::internal("Completion conversation cache capacity reached")
                        })?;
                    // The next activation removes its overlay from the index.
                    let evicted = data.contexts.remove(idle);
                    for source in &evicted.sources {
                        data.units -= source.units;
                        data.count -= source.count;
                    }
                }
                self.new_cache(self.serial(), scope.clone(), ProviderScope::Conversation)
            }
        };
        cache.active += 1;
        let context = cache.serial;
        data.contexts.push(cache);
        data.active += 1;
        drop(data);
        Ok(Acquired { project, context })
    }

    async fn turn<'a>(
        &self,
        project: &'a Project,
    ) -> Result<tokio::sync::MutexGuard<'a, Overlay>, ServiceError> {
        let overlay = project.queue.lock().await;
        if project.data().retired {
            return Err(ServiceError::internal("Completion project retired"));
        }
        Ok(overlay)
    }

    /// Starts a load unless one runs or the data is current. Returns whether to wait.
    fn start(&self, project: &Arc<Project>, serial: u64, index: usize, wait: bool) -> bool {
        let provider = self.inner.providers[index].clone();
        let now = (self.inner.now)();
        let mut data = project.data();
        let Some(cache) = data.cache(serial) else {
            return false;
        };
        let scope = cache.scope.clone();
        let Some(source) = cache.source(index) else {
            return false;
        };
        if !wait && source.expires_at > now {
            return false;
        }
        if source.pending.is_none() {
            if self.inner.loads.load(Ordering::Acquire) >= MAX_LOADS {
                source.fail();
                return false;
            }
            self.inner.loads.fetch_add(1, Ordering::AcqRel);
            source.generation += 1;
            let load = Load {
                project: project.clone(),
                serial,
                index,
                generation: source.generation,
                uncertainty: source.uncertainty,
                pending: self.serial(),
            };
            source.status = if source.updated_at.is_none() && source.count == 0 {
                Status::Loading
            } else {
                Status::Stale
            };
            source.refreshing = true;
            let (done, waiter) = watch::channel(());
            source.pending = Some((load.pending, waiter));
            let service = self.clone();
            self.inner.runtime.spawn(async move {
                let loaded = provider.load(&scope).await;
                service.finish(load, loaded).await;
                drop(done);
            });
        }
        let cached = (source.updated_at.is_some() || source.count > 0)
            && !self.inner.providers[index].access_sensitive();
        wait || !(self.inner.providers[index].remote() || cached)
    }

    async fn finish(&self, load: Load, loaded: Result<Snapshot, ServiceError>) {
        let Load {
            project,
            serial,
            index,
            generation,
            uncertainty,
            pending,
        } = &load;
        let (serial, index) = (*serial, *index);
        let ttl = self.inner.providers[index].ttl_ms();
        let committed = match loaded {
            Ok(snapshot) => {
                let mut overlay = project.queue.lock().await;
                self.commit(&load, &mut overlay, snapshot).await
            }
            Err(error) => Err(error),
        };
        if let Err(error) = committed {
            tracing::debug!(%error, "completion source failed");
            let now = (self.inner.now)();
            let changes = {
                let mut data = project.data();
                let current = data
                    .cache(serial)
                    .and_then(|cache| cache.source(index))
                    .filter(|source| source.generation == *generation)
                    .map(|source| {
                        source.fail();
                        source.expires_at = if source.uncertainty != *uncertainty {
                            0
                        } else {
                            now + ttl.max(1000)
                        };
                    });
                current.map(|()| data.changes(serial)).unwrap_or_default()
            };
            self.publish(changes);
        }
        self.inner.loads.fetch_sub(1, Ordering::AcqRel);
        let closed = self.projects().closed;
        let again = {
            let mut data = project.data();
            let demand = data.has_demand(serial);
            data.cache(serial)
                .and_then(|cache| cache.source(index))
                .is_some_and(|source| {
                    let superseded = source.generation != *generation;
                    if !superseded {
                        source.completed_generation = *generation;
                    }
                    if source.pending.as_ref().is_some_and(|(id, _)| id == pending) {
                        source.pending = None;
                    }
                    superseded || (source.uncertainty != *uncertainty && demand)
                })
        };
        if again && !closed {
            self.start(project, serial, index, true);
        }
    }

    /// Applies a loaded snapshot. The caller holds the project queue.
    async fn commit(
        &self,
        load: &Load,
        overlay: &mut Overlay,
        snapshot: Snapshot,
    ) -> Result<(), ServiceError> {
        let Load {
            project,
            serial,
            index,
            generation,
            uncertainty,
            ..
        } = load;
        let (serial, index) = (*serial, *index);
        let prepared = {
            let mut data = project.data();
            let data = &mut *data;
            if data.retired {
                return Ok(());
            }
            let (global_ids, cache) = if serial == GLOBAL {
                (None, &mut data.global)
            } else {
                let Some(cache) = data.contexts.iter_mut().find(|c| c.serial == serial) else {
                    return Ok(());
                };
                (Some(&data.global.documents), cache)
            };
            let Some(at) = cache.sources.iter().position(|s| s.provider == index) else {
                return Ok(());
            };
            if cache.sources[at].generation != *generation {
                return Ok(());
            }
            let invalid = |message: &str| Err(ServiceError::internal(message.to_owned()));
            let mut next: IndexMap<String, Arc<Document>> = IndexMap::new();
            let mut units = 0;
            for document in snapshot.documents {
                if !in_scope(&cache.scope, &document) || next.contains_key(&document.id) {
                    return invalid("Invalid completion provider scope/identity");
                }
                if cache
                    .sources
                    .iter()
                    .any(|other| other.provider != index && other.ids.contains(&document.id))
                {
                    return invalid("Duplicate completion identity");
                }
                if global_ids.is_some_and(|global| global.contains_key(&document.id)) {
                    return invalid("Overlay collides with project document");
                }
                units += document.units();
                if next.len() >= MAX_PROJECT_DOCUMENTS || units > MAX_PROJECT_UNITS {
                    return invalid("Completion provider snapshot exceeds bounds");
                }
                next.insert(document.id.clone(), Arc::new(document));
            }
            let source = &cache.sources[at];
            if data.count - source.count + next.len() > MAX_PROJECT_DOCUMENTS
                || data.units - source.units + units > MAX_PROJECT_UNITS
            {
                return invalid("Completion project metadata exceeds bounds");
            }
            if serial != GLOBAL {
                let others = cache.sources.iter().filter(|s| s.provider != index);
                let (count, total) = others.fold((next.len(), units), |sum, other| {
                    (sum.0 + other.count, sum.1 + other.units)
                });
                if count > MAX_OVERLAY_DOCUMENTS || total > MAX_OVERLAY_UNITS {
                    return invalid("Completion conversation overlay exceeds bounds");
                }
            }
            let changed: Vec<Arc<Document>> = next
                .values()
                .filter(|document| {
                    cache
                        .documents
                        .get(&document.id)
                        .is_none_or(|known| known.version != document.version)
                })
                .cloned()
                .collect();
            let remove: Vec<String> = source
                .ids
                .iter()
                .filter(|id| !next.contains_key(*id))
                .cloned()
                .collect();
            (next, units, changed, remove)
        };
        let (next, units, changed, remove) = prepared;
        let dirty = !changed.is_empty() || !remove.is_empty();
        let revision = if serial == GLOBAL && dirty {
            let update = SearchUpdate {
                upsert: changed.iter().map(|d| d.search_document()).collect(),
                remove: remove.clone(),
            };
            Some(project.index.update(update).await.map_err(index_error)?)
        } else {
            None
        };
        {
            let mut data = project.data();
            let data = &mut *data;
            if let Some(revision) = revision {
                data.revision = revision;
            }
            let cache = if serial == GLOBAL {
                &mut data.global
            } else {
                let Some(cache) = data.contexts.iter_mut().find(|c| c.serial == serial) else {
                    return Ok(());
                };
                cache
            };
            let Some(source) = cache.sources.iter_mut().find(|s| s.provider == index) else {
                return Ok(());
            };
            data.count = data.count - source.count + next.len();
            data.units = data.units - source.units + units;
            for id in &remove {
                cache.documents.shift_remove(id);
            }
            cache
                .state_seeds
                .insert(index, state_seeds(next.values().map(Arc::as_ref)));
            source.ids = next.keys().cloned().collect();
            source.count = next.len();
            source.units = units;
            cache.documents.extend(next);
            if dirty {
                cache.version += 1;
            }
        }
        // Committed before the overlay sync; a failed index write stays dirty.
        if serial != GLOBAL && overlay.active == Some(serial) {
            activate(project, overlay, serial).await?;
        }
        let now = (self.inner.now)();
        let ttl = self.inner.providers[index].ttl_ms();
        let changes = {
            let mut data = project.data();
            let Some(source) = data.cache(serial).and_then(|cache| cache.source(index)) else {
                return Ok(());
            };
            let again = source.uncertainty != *uncertainty;
            match snapshot.meta {
                Some(meta) => {
                    source.status = meta.status;
                    source.reason = meta.reason;
                    source.action = meta.action;
                    source.refreshing = meta.refreshing;
                    source.updated_at = meta.updated_at;
                }
                None => {
                    source.status = Status::Fresh;
                    source.reason = None;
                    source.action = None;
                    source.refreshing = false;
                    if !again {
                        source.updated_at = Some(now as f64);
                    }
                }
            }
            if again {
                source.status = Status::Stale;
                source.expires_at = 0;
            } else if matches!(source.status, Status::Loading | Status::Stale) {
                source.expires_at = now + ttl.min(1000);
            } else {
                source.expires_at = now + ttl;
            }
            data.changes(serial)
        };
        self.publish(changes);
        Ok(())
    }

    fn publish(&self, changes: Vec<CompletionChanged>) {
        for change in changes {
            if let Ok(data) = serde_json::to_value(&change) {
                self.inner.notices.publish("completion.changed", data);
            }
        }
    }

    fn owner(&self, context: &Cache, global: &Cache, id: &str) -> Option<usize> {
        context
            .sources
            .iter()
            .chain(&global.sources)
            .filter(|source| source.ids.contains(id))
            .map(|source| source.provider)
            .min()
    }

    fn states(&self, global: &Cache, context: &Cache) -> Vec<CompletionSourceState> {
        global
            .sources
            .iter()
            .chain(&context.sources)
            .map(|source| {
                public_state(
                    self.inner.providers[source.provider].id(),
                    source.status,
                    source.refreshing,
                    source.updated_at,
                    source.reason.clone(),
                    source.action,
                )
            })
            .collect()
    }
}

struct Load {
    project: Arc<Project>,
    serial: u64,
    index: usize,
    generation: u64,
    uncertainty: u64,
    pending: u64,
}

/// Waits for a load that satisfies this request. A useful stale load does even if an
/// uncertain follow-up starts; a hard supersession waits for its replacement.
async fn settled(project: &Project, serial: u64, index: usize) {
    let mut wanted = None;
    loop {
        let (pending, mut waiter) = {
            let mut data = project.data();
            let Some(source) = data.cache(serial).and_then(|cache| cache.source(index)) else {
                return;
            };
            wanted.get_or_insert(source.generation);
            let Some(pending) = source.pending.clone() else {
                return;
            };
            pending
        };
        // Ends when the load drops its sender.
        let _ = waiter.changed().await;
        let mut data = project.data();
        let Some(source) = data.cache(serial).and_then(|cache| cache.source(index)) else {
            return;
        };
        let needed = wanted.unwrap_or(0).max(source.hard_generation);
        let stuck = source
            .pending
            .as_ref()
            .is_some_and(|(id, _)| *id == pending);
        if source.completed_generation >= needed || stuck {
            return;
        }
    }
}

/// Installs a conversation's overlay. The caller holds the project queue.
async fn activate(
    project: &Project,
    overlay: &mut Overlay,
    serial: u64,
) -> Result<(), ServiceError> {
    let (update, installed, version) = {
        let data = project.data();
        let cache = data
            .contexts
            .iter()
            .find(|cache| cache.serial == serial)
            .filter(|_| !data.retired)
            .ok_or_else(retired_context)?;
        if overlay.active == Some(serial) && overlay.version == cache.version {
            return Ok(());
        }
        let mut update = SearchUpdate::default();
        let mut installed = HashMap::new();
        for (id, document) in &cache.documents {
            if overlay.installed.get(id) != Some(&document.version) {
                if data.global.documents.contains_key(id) {
                    return Err(ServiceError::internal(
                        "Overlay collides with project document",
                    ));
                }
                update.upsert.push(document.search_document());
            }
            installed.insert(id.clone(), document.version.clone());
        }
        update.remove = overlay
            .installed
            .keys()
            .filter(|id| !installed.contains_key(*id))
            .cloned()
            .collect();
        (update, installed, cache.version)
    };
    if !update.upsert.is_empty() || !update.remove.is_empty() {
        let revision = project.index.update(update).await.map_err(index_error)?;
        project.data().revision = revision;
    }
    overlay.active = Some(serial);
    overlay.installed = installed;
    overlay.version = version;
    Ok(())
}

async fn retire(project: Arc<Project>) {
    project.data().retired = true;
    let _turn = project.queue.lock().await;
    project.index.close().await;
    let mut data = project.data();
    data.global.documents.clear();
    data.global.state_seeds.clear();
    data.contexts.clear();
}

/// The matches as items, with match ranges projected onto label and detail.
fn items(
    context: &Cache,
    global: &Cache,
    matches: &[SearchItem],
) -> Result<Vec<CompletionItem>, ServiceError> {
    let mut items = Vec::new();
    for found in matches {
        let Some(document) = context
            .documents
            .get(&found.id)
            .or_else(|| global.documents.get(&found.id))
            .filter(|document| in_scope(&context.scope, document))
        else {
            continue;
        };
        let mut item = document.item.clone();
        if item.kind != document.kind {
            return Err(ServiceError::internal("Invalid completion provider kind"));
        }
        let ranges = |fields: &[(u32, u32)]| {
            let mut ranges: Vec<(u64, u64)> = Vec::new();
            for &(index, offset) in fields {
                for field in found.matches.iter().filter(|m| m.field_index == index) {
                    ranges.extend(
                        field
                            .ranges
                            .iter()
                            .map(|&[from, to]| (u64::from(from + offset), u64::from(to + offset))),
                    );
                }
            }
            ranges.sort_by_key(|range| range.0);
            ranges
        };
        item.document_id = Some(document.id.clone());
        item.version = Some(document.version.clone());
        item.match_ranges = Some(ranges(&document.display_fields));
        item.detail_match_ranges = Some(ranges(&document.detail_fields));
        item.sort_score = Some(found.lexical_score + document.state_boost);
        item.score_factors = Some(CompletionItemScoreFactors {
            lexical: found.lexical_score,
            usage: 0.0,
            state: document.state_boost,
        });
        items.push(item);
    }
    Ok(items)
}
