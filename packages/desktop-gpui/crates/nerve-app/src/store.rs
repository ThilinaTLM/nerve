//! App state: connection, projects, conversation lists, the open threads (one
//! per centre tab) and routing of live events. Views observe [`Store`] and
//! [`Thread`].

use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;

use futures::StreamExt;
use gpui::{AppContext, Context, Entity, EventEmitter, Task};
use nerve_client::contracts::operations::{
    AsyncBashCancel, ConversationCompact, ConversationCreate, ConversationDelete,
    ConversationForcePush, ConversationGetHistory, ConversationGetSnapshot, ConversationList,
    ConversationStop, ConversationUpdate, InputCancel, InputSubmit, ProjectCreate, ProjectDelete,
    ProjectList,
};
use nerve_client::contracts::operations::{
    ConversationCancelCompaction, ConversationContinue, ConversationRetryResponse,
};
use nerve_client::contracts::operations::{ConversationFork, ConversationSelectHead};
use nerve_client::contracts::{
    AgentConfigurationChangedNotice, AsyncBash, CompactionOperation, ConversationAsyncBashNotice,
    ConversationCompactionNotice, ConversationDefaultsChangedNotice, ConversationQueueNotice,
    QueuedInput,
};
use nerve_client::contracts::{
    AsyncBashCancelParams, ConversationCreateParamsAgentProfile, ConversationUpdateParams,
    ConversationUpdateParamsPatch, InputCancelParams,
};
use nerve_client::contracts::{
    ConversationChangedNotice, ConversationCreateParams, ConversationCreateParamsConfig,
    ConversationDeletedNotice, ConversationEvent, ConversationGetHistoryParams,
    ConversationGetSnapshotParams, ConversationHeadNotice, ConversationListParams,
    ConversationLiveNotice, ConversationStopParams, ConversationSummary, ConversationSummaryStatus,
    ConversationToolCallNotice, ConversationToolCallNoticeToolCall, InputSubmitParams,
    InputSubmitParamsSource, Notice, Project, ProjectCreateParams, ProjectDeleteParams,
    ProjectListParams, StatusResponse,
};
use nerve_client::contracts::{ConversationForkParams, ConversationSelectHeadParams};
use nerve_client::{
    Channel, Client, ClientEvent, DaemonState, DaemonTarget, Lifecycle, StreamCursor, StreamEvent,
    Supervisor, conversation_stream, create_id,
};

use crate::backend::{Health, Inputs, Retry};

use crate::composer::state::Target;
use crate::dev::load_timing::LoadTiming;
use crate::files::FilesModel;
use crate::git::GitWorkspace;
use crate::github::PrModel;
use crate::launches::LaunchModel;
use crate::local_storage::LocalStorage;
use crate::tabs::{
    CommandTab, DraftId, DraftTab, PreviewSection, RequestPreviewTab, SavedTabs, TabKey, Tabs,
};
use crate::transcript::{RunContext, Transcript};

/// The tab sessions' key in [`LocalStorage`].
const TABS_KEY: &str = "tabs";

/// How long the status bar offers a fork that finished out of view.
const FORKED_OFFER: std::time::Duration = std::time::Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq)]
pub enum Connection {
    Connecting,
    Connected,
    Disconnected(String),
}

/// A daemon channel's client and its events.
pub(crate) type EventChannel = (
    Client,
    futures::channel::mpsc::UnboundedReceiver<ClientEvent>,
);

pub struct Store {
    client: Client,
    pub connection: Connection,
    pub projects: Vec<Project>,
    /// Top-level conversations per project, in display order.
    pub conversations: HashMap<String, Vec<ConversationSummary>>,
    pub selected_project: Option<String>,
    /// The open tabs (conversations and drafts) in order, and the active one.
    pub tabs: Tabs,
    /// The persisted sessions, kept until the project and conversation lists
    /// are known and stale tabs can be dropped; tabs are not saved before.
    pending_tabs: Option<SavedTabs>,
    /// The loaded state of the open conversation tabs.
    pub threads: Vec<Entity<Thread>>,
    /// The sub-agent each conversation tab shows in place of its lead.
    pub agent_views: crate::agent_view::AgentViews,
    /// Root conversations whose finished, failed or interrupted result the
    /// user has not opened yet. Session-only.
    pub unseen: std::collections::HashSet<String>,
    /// Project visit times and the last selected project.
    pub memory: crate::projects::ProjectMemory,
    /// The user's home directory, for `~` paths.
    pub home: Option<String>,
    pub sending: bool,
    /// Source conversations with a fork in flight. A second fork of the same
    /// source is ignored until the first ends, and their history actions
    /// stay locked meanwhile (the web's `isForking`).
    pub forking: std::collections::HashSet<String>,
    /// A fork that finished while its source was not in view: the status
    /// bar offers to open it for a while (id, title).
    pub forked: Option<(String, String)>,
    forked_clear: Option<Task<()>>,
    pub error: Option<String>,
    /// The daemon this app started, and what it is doing; `None` when
    /// another process owns the daemon.
    supervisor: Option<(Supervisor, DaemonState)>,
    /// The server lifecycle, polled while disconnected (startup and upgrade
    /// progress, a failed startup).
    lifecycle: Option<Lifecycle>,
    /// Whether this session has connected once: before, the window shows a
    /// startup screen; after, an overlay over the stale workspace.
    pub ever_connected: bool,
    /// The workbench channel: mention search, profiles, providers, prompt
    /// suggestions, dictation status.
    pub workbench: Client,
    /// The selected project's git snapshot (status bar, Git Changes).
    pub git: Entity<GitWorkspace>,
    /// Each GitHub repository's pull requests (Pull Requests panel, PR tabs).
    pub prs: Entity<PrModel>,
    /// Runs and saved launches (status bar, Launches panel, launch output).
    pub launches: Entity<LaunchModel>,
    /// The selected project's directory cache and file operations.
    #[allow(dead_code)] // read by the Files panel
    pub files: Entity<FilesModel>,
    /// The daemon's home, for HTTP (attachments, dictation).
    pub daemon: DaemonTarget,
    /// The daemon's status (id, data directory, version), read on connect.
    /// Shared by the status bar and the composer's session details.
    pub daemon_status: Option<StatusResponse>,
    /// Background commands seen in snapshots and notices, by id, for opening
    /// their output tabs by id.
    pub async_bash: HashMap<String, AsyncBash>,
    /// File tabs with unsaved changes (see [`Store::close_tab`]).
    dirty_files: HashSet<TabKey>,
    /// The tab to activate when a guarded [`Store::close_tabs`] finishes and
    /// the active tab was among the closed ones.
    pending_close_focus: Option<TabKey>,
    /// The active file tab's cursor and format, for the status bar.
    pub file_readout: Option<crate::files::pane::Readout>,
    _events: Task<()>,
    _workbench_events: Task<()>,
    _daemon: Option<Task<()>>,
    _lifecycle_poll: Task<()>,
}

/// The lifecycle poll's interval while disconnected.
const LIFECYCLE_POLL: std::time::Duration = std::time::Duration::from_millis(500);

/// What the composer and catalogs react to.
pub enum StoreEvent {
    Connected,
    WorkbenchConnected,
    /// A draft tab went away (closed, or it became a conversation): its
    /// settings can go.
    DraftClosed(DraftId),
    /// A draft's first message was accepted; its composer text is spent.
    DraftSent {
        conversation_id: String,
    },
    AgentConfigurationChanged(AgentConfigurationChangedNotice),
    ConversationDefaultsChanged,
    /// A file tab was opened or activated; `line` retargets it.
    FileOpened {
        key: TabKey,
        line: Option<u32>,
    },
    /// Tabs with unsaved changes were asked to close; the workspace asks
    /// the user, then calls [`Store::close_tabs_now`].
    CloseGuard(Vec<TabKey>),
    /// A conversation's background commands changed (a notice or a freshly
    /// loaded snapshot).
    AsyncBashChanged {
        conversation_id: String,
        async_bash: Vec<AsyncBash>,
    },
    /// `completion.changed`, `agentProfiles.changed`, `transcription.changed`, …
    WorkbenchNotice {
        event_type: String,
        data: serde_json::Value,
    },
}

impl EventEmitter<StoreEvent> for Store {}
/// Client-side notices for the header notifications ([`Store::notify`]).
impl EventEmitter<crate::notifications::LocalNotice> for Store {}

/// The conversation channel and the daemon's address, for views that fetch
/// on demand (tool call details, result images) without holding the store.
#[derive(Clone)]
pub struct DaemonAccess {
    pub client: Client,
    pub target: DaemonTarget,
}

impl gpui::Global for DaemonAccess {}

impl DaemonAccess {
    /// Fetches a call's full stored result and what the agent saw (the
    /// "See Details" dialog). The caller awaits it on its own task.
    pub fn tool_call_details(
        &self,
        conversation_id: String,
        tool_call_id: String,
    ) -> impl std::future::Future<
        Output = Result<
            nerve_client::contracts::ToolCallGetDetailsResult,
            nerve_client::ClientError,
        >,
    > + use<> {
        let client = self.client.clone();
        async move {
            client
                .request::<nerve_client::contracts::operations::ToolCallGetDetails>(
                    &nerve_client::contracts::ToolCallGetDetailsParams {
                        conversation_id,
                        tool_call_id,
                    },
                )
                .await
        }
    }

    /// Resolves a pending approval, question, plan review or configuration
    /// block (`interaction.resolve`). `resolution` is the contract's
    /// `InteractionResolution` as JSON; each call gets a fresh request id.
    /// The caller awaits it on its own task and shows failures inline.
    pub fn resolve_interaction(
        &self,
        tool_call_id: String,
        resolution: serde_json::Value,
    ) -> impl std::future::Future<Output = Result<InteractionOutcome, String>> + use<> {
        let client = self.client.clone();
        async move {
            let params: nerve_client::contracts::InteractionResolveParams =
                serde_json::from_value(serde_json::json!({
                    "toolCallId": tool_call_id,
                    "resolutionRequestId": create_id("input"),
                    "resolution": resolution,
                }))
                .map_err(|e| format!("Invalid resolution: {e}"))?;
            let result = client
                .request::<nerve_client::contracts::operations::InteractionResolve>(&params)
                .await
                .map_err(|e| e.to_string())?;
            let status = serde_json::to_value(&result)
                .ok()
                .and_then(|v| v.get("status").and_then(|s| s.as_str()).map(str::to_string));
            let reason = serde_json::to_value(&result)
                .ok()
                .and_then(|v| v.get("reason").and_then(|s| s.as_str()).map(str::to_string));
            Ok(match status.as_deref() {
                Some("refresh_required") => InteractionOutcome::RefreshRequired { reason },
                Some("unavailable") => InteractionOutcome::Unavailable,
                _ => InteractionOutcome::Resolved,
            })
        }
    }
}

/// What `interaction.resolve` reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InteractionOutcome {
    /// Resolved, or applied (a plan review that changed the profile).
    Resolved,
    /// A plan review whose profile or configuration changed meanwhile; it
    /// stays open for a new confirmation.
    RefreshRequired { reason: Option<String> },
    /// The configuration could not be read; the review stays open.
    Unavailable,
}

impl Store {
    /// `daemon` is the supervisor of the daemon this app started and its
    /// state changes.
    pub fn new(
        target: DaemonTarget,
        daemon: Option<(
            Supervisor,
            futures::channel::mpsc::UnboundedReceiver<DaemonState>,
        )>,
        cx: &mut Context<Self>,
    ) -> Self {
        let conversations = Client::connect(target.clone(), Channel::Conversations);
        let workbench = Client::connect(target.clone(), Channel::Workbench);
        Self::with_channels(target, daemon, conversations, workbench, cx)
    }

    /// A store over already created channels; tests pass offline clients and
    /// feed the events.
    pub(crate) fn with_channels(
        target: DaemonTarget,
        daemon: Option<(
            Supervisor,
            futures::channel::mpsc::UnboundedReceiver<DaemonState>,
        )>,
        (client, mut events): EventChannel,
        (workbench, mut workbench_events): EventChannel,
        cx: &mut Context<Self>,
    ) -> Self {
        let (supervisor, daemon_states) = daemon.unzip();
        cx.set_global(DaemonAccess {
            client: client.clone(),
            target: target.clone(),
        });
        let workbench_pump = cx.spawn(async move |this, cx| {
            while let Some(event) = workbench_events.next().await {
                let event = match event {
                    ClientEvent::Connected { .. } => StoreEvent::WorkbenchConnected,
                    ClientEvent::Notice { event_type, data } => {
                        StoreEvent::WorkbenchNotice { event_type, data }
                    }
                    _ => continue,
                };
                if this.update(cx, |_, cx| cx.emit(event)).is_err() {
                    break;
                }
            }
        });
        let pump = cx.spawn(async move |this, cx| {
            while let Some(event) = events.next().await {
                if this
                    .update(cx, |store, cx| store.handle(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let store = cx.entity();
        let git = cx.new(|cx| GitWorkspace::new(&store, workbench.clone(), cx));
        let files = cx.new(|cx| FilesModel::new(&store, &git, workbench.clone(), cx));
        let prs = cx.new(|cx| PrModel::new(&store, &git, workbench.clone(), cx));
        let launches = cx.new(|cx| LaunchModel::new(&store, workbench.clone(), cx));
        let mut this = Self {
            client,
            connection: Connection::Connecting,
            projects: Vec::new(),
            conversations: HashMap::new(),
            selected_project: None,
            tabs: Tabs::default(),
            async_bash: HashMap::new(),
            dirty_files: HashSet::new(),
            pending_close_focus: None,
            file_readout: None,
            pending_tabs: LocalStorage::get(cx, TABS_KEY),
            threads: Vec::new(),
            agent_views: Default::default(),
            unseen: Default::default(),
            memory: crate::projects::ProjectMemory::load(cx),
            home: std::env::var("HOME").ok(),
            sending: false,
            forking: Default::default(),
            forked: None,
            forked_clear: None,
            error: None,
            supervisor: supervisor.map(|s| (s, DaemonState::Starting)),
            lifecycle: None,
            ever_connected: false,
            workbench,
            git,
            prs,
            launches,
            files,
            _lifecycle_poll: Self::poll_lifecycle(target.clone(), cx),
            daemon: target,
            daemon_status: None,
            _events: pump,
            _workbench_events: workbench_pump,
            _daemon: daemon_states.map(|mut states| {
                cx.spawn(async move |this, cx| {
                    while let Some(state) = states.next().await {
                        if this
                            .update(cx, |store, cx| store.daemon_state(state, cx))
                            .is_err()
                        {
                            break;
                        }
                    }
                })
            }),
        };
        this.load_status(cx);
        this
    }

    /// Reads the daemon's status over HTTP; the status bar and the session
    /// details in the context popover share it.
    fn load_status(&mut self, cx: &mut Context<Self>) {
        let target = self.daemon.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { nerve_client::get_status(&target) })
                .await;
            let _ = this.update(cx, |store, cx| match result {
                Ok(status) => {
                    store.daemon_status = Some(status);
                    cx.notify();
                }
                Err(e) => log::warn!("client-config: {e:#}"),
            });
        })
        .detach();
    }

    fn daemon_state(&mut self, state: DaemonState, cx: &mut Context<Self>) {
        self.push_log("daemon", format!("{state:?}"));
        if state == DaemonState::Adopted {
            // Another process owns the home now; just connect to it.
            self.supervisor = None;
        } else if let Some((_, current)) = &mut self.supervisor {
            *current = state;
        }
        cx.notify();
    }

    /// Reads `/api/lifecycle` while the conversation channel is down, so the
    /// window can show startup and upgrade progress or a failed startup.
    fn poll_lifecycle(target: DaemonTarget, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LIFECYCLE_POLL).await;
                let Ok(connected) =
                    this.read_with(cx, |s, _| s.connection == Connection::Connected)
                else {
                    break;
                };
                if connected {
                    continue;
                }
                let target = target.clone();
                let lifecycle = cx
                    .background_spawn(async move { nerve_client::get_lifecycle(&target).ok() })
                    .await;
                let updated = this.update(cx, |s, cx| {
                    // A late answer must not outlive the connection.
                    if s.connection != Connection::Connected && s.lifecycle != lifecycle {
                        s.lifecycle = lifecycle;
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
    }

    /// What the window shows about the daemon.
    pub fn health(&self) -> Health {
        Health::of(Inputs {
            owned: self.supervisor.as_ref().map(|(_, state)| state),
            connection: &self.connection,
            lifecycle: self.lifecycle.as_ref(),
            ever_connected: self.ever_connected,
        })
    }

    /// Whether this app started the daemon (and can restart it).
    pub fn owns_daemon(&self) -> bool {
        self.supervisor.is_some()
    }

    /// Restarts the daemon this app started.
    pub fn restart_daemon(&mut self) {
        if let Some((supervisor, _)) = &self.supervisor {
            supervisor.restart();
        }
    }

    /// The Retry of a failed startup.
    pub fn retry(&mut self, retry: Retry, cx: &mut Context<Self>) {
        match retry {
            Retry::RestartDaemon => self.restart_daemon(),
            Retry::RetryStartup => {
                let target = self.daemon.clone();
                cx.spawn(async move |this, cx| {
                    let result = cx
                        .background_spawn(async move { nerve_client::retry_lifecycle(&target) })
                        .await;
                    if let Err(e) = result {
                        let _ = this.update(cx, |s, cx| {
                            s.error = Some(format!("{e:#}"));
                            cx.notify();
                        });
                    }
                })
                .detach();
            }
        }
    }

    /// The conversation channel's client.
    pub fn client(&self) -> Client {
        self.client.clone()
    }

    /// The conversation in the active tab, if the active tab is one.
    pub fn active_conversation(&self) -> Option<&str> {
        self.tabs.active_conversation()
    }

    fn push_log(&mut self, kind: &'static str, text: impl Into<String>) {
        log::debug!("{kind}: {}", text.into());
    }

    /// Posts a transient notice to the header notifications (not persisted).
    pub fn notify(
        &mut self,
        level: crate::notifications::Level,
        title: impl Into<String>,
        detail: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        cx.emit(crate::notifications::LocalNotice {
            level,
            title: title.into(),
            detail: detail.into(),
        });
    }

    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn summary(&self, conversation_id: &str) -> Option<&ConversationSummary> {
        self.conversations
            .values()
            .flatten()
            .find(|c| c.id == conversation_id)
    }

    fn handle(&mut self, event: ClientEvent, cx: &mut Context<Self>) {
        nerve_ui::perf_count!(&match &event {
            ClientEvent::StreamEvents { .. } => "client.stream".to_string(),
            ClientEvent::Notice { event_type, .. } => format!("client.notice.{event_type}"),
            _ => "client.connection".to_string(),
        });
        match event {
            ClientEvent::Connecting => {
                self.connection = Connection::Connecting;
                self.push_log("client", "connecting");
            }
            ClientEvent::Connected { .. } => {
                self.connection = Connection::Connected;
                self.ever_connected = true;
                self.lifecycle = None;
                self.push_log("client", "connected");
                self.reload(cx);
                self.load_status(cx);
                cx.emit(StoreEvent::Connected);
            }
            ClientEvent::Disconnected { reason, .. } => {
                self.push_log("client", format!("disconnected: {reason}"));
                self.connection = Connection::Disconnected(reason);
                for thread in &self.threads {
                    thread.update(cx, |t, cx| {
                        t.transcript.clear_live();
                        cx.notify();
                    });
                }
            }
            ClientEvent::Notice { event_type, data } => {
                if event_type != ConversationLiveNotice::TYPE {
                    let id = data
                        .get("conversationId")
                        .or_else(|| data.get("summary").and_then(|s| s.get("id")))
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();
                    self.push_log("notice", format!("{event_type} {id}"));
                }
                // Notifies by itself, for the notices that change the store.
                self.handle_notice(&event_type, data, cx);
                return;
            }
            ClientEvent::StreamEvents { stream, events } => {
                self.push_log("stream", format!("{stream} +{}", events.len()));
                let thread = self
                    .threads
                    .iter()
                    .find(|t| conversation_stream(&t.read(cx).id) == stream)
                    .cloned();
                if let Some(thread) = thread {
                    let id = thread.read(cx).id.clone();
                    let gap = thread.update(cx, |t, cx| t.apply_stream(&stream, events, cx));
                    if gap {
                        self.load_thread(thread, cx);
                    } else {
                        self.sync_run(&id, cx);
                    }
                }
            }
            ClientEvent::SubscriptionUpdated(_) => return,
        }
        cx.notify();
    }

    fn handle_notice(&mut self, event_type: &str, data: serde_json::Value, cx: &mut Context<Self>) {
        fn parse<N: Notice>(data: serde_json::Value) -> Option<N> {
            serde_json::from_value(data)
                .map_err(|e| log::warn!("bad {} notice: {e}", N::TYPE))
                .ok()
        }
        match event_type {
            t if t == ConversationChangedNotice::TYPE => {
                let Some(notice) = parse::<ConversationChangedNotice>(data) else {
                    return;
                };
                if let Some(parent) = notice.summary.parent_conversation_id.clone() {
                    // A sub-agent: keep its parent's agent list current.
                    self.update_thread(&parent, cx, |t| {
                        t.children.retain(|c| c.id != notice.summary.id);
                        t.children.push(notice.summary);
                    });
                    self.sync_run(&parent, cx);
                    // The composer's agent list reads the parent's thread.
                    cx.notify();
                    return;
                }
                let viewing = self.active_conversation() == Some(notice.summary.id.as_str());
                let list = self.conversations.entry(notice.project_id).or_default();
                let previous = list
                    .iter()
                    .position(|c| c.id == notice.summary.id)
                    .map(|ix| list.remove(ix));
                // A result the user is not looking at stays marked until
                // they open it (the web app's `unseen-results`).
                if previous
                    .as_ref()
                    .is_some_and(|p| crate::activity::ends_with_result(p, &notice.summary))
                    && !viewing
                {
                    self.unseen.insert(notice.summary.id.clone());
                }
                let id = notice.summary.id.clone();
                list.push(notice.summary);
                sort_conversations(list);
                // Its status is part of what the transcript's tail shows.
                self.sync_run(&id, cx);
            }
            t if t == ConversationDeletedNotice::TYPE => {
                let Some(notice) = parse::<ConversationDeletedNotice>(data) else {
                    return;
                };
                if let Some(list) = self.conversations.get_mut(&notice.project_id) {
                    list.retain(|c| c.id != notice.conversation_id);
                }
                self.close_conversation(&notice.conversation_id, cx);
            }
            t if t == ConversationLiveNotice::TYPE => {
                let Some(notice) = parse::<ConversationLiveNotice>(data) else {
                    return;
                };
                if let Some(thread) = self.thread_for(&notice.conversation_id, cx) {
                    thread.update(cx, |t, cx| {
                        t.transcript.apply_live(notice.delta);
                        // Output is a visible change for the activity row.
                        t.transcript.tick(now_ms());
                        t.schedule_tick(cx);
                        cx.notify();
                    });
                }
                // Only the thread changed, and its transcript observes it.
                return;
            }
            t if t == ConversationToolCallNotice::TYPE => {
                let Some(notice) = parse::<ConversationToolCallNotice>(data) else {
                    return;
                };
                if let Some(thread) = self.thread_for(&notice.conversation_id, cx) {
                    thread.update(cx, |t, cx| {
                        match notice.tool_call {
                            ConversationToolCallNoticeToolCall::ToolCall(call) => {
                                t.transcript.set_tool_state(call);
                            }
                            ConversationToolCallNoticeToolCall::Object { id, .. } => {
                                t.transcript.remove_tool_state(&id);
                            }
                        }
                        cx.notify();
                    });
                    self.sync_run(&notice.conversation_id, cx);
                }
            }
            t if t == ConversationQueueNotice::TYPE => {
                let Some(notice) = parse::<ConversationQueueNotice>(data) else {
                    return;
                };
                self.update_thread(&notice.conversation_id, cx, |t| t.queue = notice.queue);
                self.sync_run(&notice.conversation_id, cx);
            }
            t if t == ConversationAsyncBashNotice::TYPE => {
                let Some(notice) = parse::<ConversationAsyncBashNotice>(data) else {
                    return;
                };
                let conversation_id = notice.conversation_id;
                let async_bash = notice.async_bash;
                for bash in &async_bash {
                    self.async_bash.insert(bash.id.clone(), bash.clone());
                }
                self.update_thread(&conversation_id, cx, |t| t.async_bash = async_bash.clone());
                self.sync_run(&conversation_id, cx);
                cx.emit(StoreEvent::AsyncBashChanged {
                    conversation_id,
                    async_bash,
                });
            }
            t if t == ConversationCompactionNotice::TYPE => {
                let Some(notice) = parse::<ConversationCompactionNotice>(data) else {
                    return;
                };
                self.update_thread(&notice.conversation_id, cx, |t| {
                    t.compaction = Some(notice.compaction)
                });
                self.sync_run(&notice.conversation_id, cx);
            }
            t if t == AgentConfigurationChangedNotice::TYPE => {
                if let Some(notice) = parse::<AgentConfigurationChangedNotice>(data) {
                    cx.emit(StoreEvent::AgentConfigurationChanged(notice));
                }
                return;
            }
            t if t == ConversationDefaultsChangedNotice::TYPE => {
                if parse::<ConversationDefaultsChangedNotice>(data).is_some() {
                    cx.emit(StoreEvent::ConversationDefaultsChanged);
                }
                return;
            }
            t if t == ConversationHeadNotice::TYPE => {
                let Some(notice) = parse::<ConversationHeadNotice>(data) else {
                    return;
                };
                if let Some(thread) = self.thread_for(&notice.conversation_id, cx) {
                    // A head that is not ours means a branch switch: reload.
                    let ours = thread.read(cx).transcript.head().map(str::to_string);
                    if notice.head_event_id != ours && thread.read(cx).loaded {
                        self.load_thread(thread, cx);
                    }
                }
            }
            _ => return,
        }
        cx.notify();
    }

    /// Re-derives a conversation's queued prompts and activity row from its
    /// status and queue.
    fn sync_run(&self, conversation_id: &str, cx: &mut Context<Self>) {
        let status = self.summary(conversation_id).map(|c| c.status);
        if let Some(thread) = self.thread_for(conversation_id, cx) {
            thread.update(cx, |t, cx| {
                if t.loaded {
                    t.sync_run(status, cx);
                }
            });
        }
    }

    fn update_thread(
        &self,
        conversation_id: &str,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut Thread),
    ) {
        if let Some(thread) = self.thread_for(conversation_id, cx) {
            thread.update(cx, |t, cx| {
                update(t);
                cx.notify();
            });
        }
    }

    pub fn thread_for(&self, conversation_id: &str, cx: &gpui::App) -> Option<Entity<Thread>> {
        self.threads
            .iter()
            .find(|t| t.read(cx).id == conversation_id)
            .cloned()
    }

    /// Reloads a conversation's snapshot and history (`Refresh` on its tab).
    pub fn refresh_conversation(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        if let Some(thread) = self.thread_for(conversation_id, cx) {
            self.load_thread(thread, cx);
        }
    }

    /// The project to select when none is: the last selected project, else
    /// the most recently visited, else the first.
    fn default_project(&self, projects: &[Project]) -> Option<String> {
        let key = |p: &Project| crate::projects::project_key(&p.directory);
        let remembered = self.memory.selected.as_deref();
        projects
            .iter()
            .find(|p| Some(key(p).as_str()) == remembered)
            .or_else(|| {
                projects
                    .iter()
                    .filter_map(|p| self.memory.recency.get(&key(p)).map(|t| (t, p)))
                    .max_by_key(|(t, _)| **t)
                    .map(|(_, p)| p)
            })
            .or(projects.first())
            .map(|p| p.id.clone())
    }

    /// Loads projects and every project's conversations (listing a project is
    /// also what makes the daemon send its `conversation.changed` notices).
    fn reload(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let projects = match client
                .request::<ProjectList>(&ProjectListParams::default())
                .await
            {
                Ok(projects) => projects.0,
                Err(e) => {
                    let _ = this.update(cx, |s, cx| {
                        s.error = Some(e.to_string());
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = this.update(cx, |s, cx| {
                let still_there = s
                    .selected_project
                    .as_deref()
                    .is_some_and(|id| projects.iter().any(|p| p.id == id));
                if !still_there {
                    s.selected_project = s.default_project(&projects);
                    if let Some(id) = &s.selected_project {
                        s.tabs.select_project(id);
                    }
                }
                s.projects = projects.clone();
                cx.notify();
            });
            for project in projects {
                let result = client
                    .request::<ConversationList>(&ConversationListParams {
                        project_id: project.id.clone(),
                        parent_conversation_id: None,
                    })
                    .await;
                let _ = this.update(cx, |s, cx| {
                    match result {
                        Ok(list) => {
                            let mut list: Vec<_> = list
                                .0
                                .into_iter()
                                .filter(|c| c.parent_conversation_id.is_none())
                                .collect();
                            sort_conversations(&mut list);
                            s.conversations.insert(project.id.clone(), list);
                        }
                        Err(e) => s.error = Some(e.to_string()),
                    }
                    cx.notify();
                });
            }
            let _ = this.update(cx, |s, cx| {
                s.restore_tabs(cx);
                for thread in s.threads.clone() {
                    s.load_thread(thread, cx);
                }
            });
        })
        .detach();
    }

    /// Switches the project: the sidebar, and the centre's tabs, which are
    /// the project's own (each project keeps its tabs and active tab).
    pub fn select_project(&mut self, project_id: String, cx: &mut Context<Self>) {
        self.visit(&project_id, cx);
        self.tabs.select_project(&project_id);
        self.selected_project = Some(project_id);
        self.show_session(cx);
        cx.notify();
    }

    /// After the current session changed: loads its conversations, marks
    /// the active one seen and saves the sessions.
    fn show_session(&mut self, cx: &mut Context<Self>) {
        for id in self.tabs.conversations_of(&self.tabs_project()) {
            self.ensure_thread(&id, cx);
        }
        self.mark_active_seen();
        self.persist_tabs(cx);
    }

    fn tabs_project(&self) -> String {
        self.selected_project.clone().unwrap_or_default()
    }

    /// Saves the tab sessions, once the persisted ones have been restored.
    fn persist_tabs(&self, cx: &mut gpui::App) {
        if self.pending_tabs.is_none() {
            LocalStorage::set(cx, TABS_KEY, &self.tabs.snapshot());
        }
    }

    /// Brings back the persisted tab sessions, minus projects, conversations
    /// and drafts that no longer exist.
    fn restore_tabs(&mut self, cx: &mut Context<Self>) {
        let Some(saved) = self.pending_tabs.take() else {
            return;
        };
        let drafts = crate::composer::drafts::all(cx);
        let projects: std::collections::HashSet<&str> =
            self.projects.iter().map(|p| p.id.as_str()).collect();
        let conversations = &self.conversations;
        self.tabs.restore(
            saved,
            |p| projects.contains(p),
            |p, id| {
                conversations
                    .get(p)
                    .is_some_and(|list| list.iter().any(|c| c.id == id))
            },
            |id| drafts.contains_key(&format!("draft:{id}")),
        );
        self.show_session(cx);
        cx.notify();
    }

    /// Remembers that the user worked in `project_id` now.
    fn visit(&mut self, project_id: &str, cx: &mut gpui::App) {
        if let Some(dir) = self.project(project_id).map(|p| p.directory.clone()) {
            self.memory.visit(&dir, cx);
        }
    }

    /// Every project for the title bar, most recently visited first.
    pub fn project_items(&self) -> Vec<crate::projects::ProjectItem> {
        crate::projects::build_items(
            &self.projects,
            &self.conversations,
            self.home.as_deref(),
            &self.memory.recency,
        )
    }

    /// Selects the project at `directory`, adding it to Nerve first when it
    /// is new.
    pub fn open_folder(&mut self, directory: String, cx: &mut Context<Self>) {
        let key = crate::projects::project_key(&directory);
        if let Some(id) = self
            .projects
            .iter()
            .find(|p| crate::projects::project_key(&p.directory) == key)
            .map(|p| p.id.clone())
        {
            self.select_project(id, cx);
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .request::<ProjectCreate>(&ProjectCreateParams {
                    id: create_id("proj"),
                    name: crate::projects::folder_name(&key).to_string(),
                    directory: key.clone(),
                })
                .await;
            let _ = this.update(cx, |s, cx| match result {
                Ok(project) => {
                    let id = project.id.clone();
                    s.projects.retain(|p| p.id != id);
                    s.projects.push(project);
                    s.conversations.entry(id.clone()).or_default();
                    s.select_project(id, cx);
                }
                Err(e) => {
                    s.error = Some(format!("Could not open {key}: {e}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Opens a new draft tab in the selected project and activates it. The
    /// newest unopened saved text of the project comes back with it. Does
    /// nothing without a selected project.
    pub fn new_draft(&mut self, profile: Option<String>, cx: &mut Context<Self>) {
        let Some(project_id) = self.selected_project.clone() else {
            return;
        };
        let saved = crate::composer::drafts::all(cx);
        let restored = crate::composer::drafts::restorable(&saved, &project_id, |id| {
            self.tabs.draft(id).is_some()
        });
        let has_text = restored.is_some();
        self.tabs.select_project(&project_id);
        self.tabs.open_draft(DraftTab {
            id: restored.unwrap_or_else(|| create_id("draft")),
            project_id,
            profile,
            has_text,
        });
        self.persist_tabs(cx);
        cx.notify();
    }

    /// Records whether the draft's composer holds unsent text.
    pub fn set_draft_has_text(&mut self, id: &str, has_text: bool, cx: &mut Context<Self>) {
        if let Some(draft) = self.tabs.draft_mut(id)
            && draft.has_text != has_text
        {
            draft.has_text = has_text;
            cx.notify();
        }
    }

    /// Activates an open tab and selects its project.
    pub fn activate_tab(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        if !self.tabs.activate(key) {
            return;
        }
        self.mark_active_seen();
        self.persist_tabs(cx);
        cx.notify();
    }

    /// Closes the active tab, whatever its kind.
    pub fn close_active_tab(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = self.tabs.active().cloned() {
            self.close_tab(&key, cx);
        }
    }

    /// Closes a tab; the neighbour to the right (else left) becomes active.
    /// A draft's text stays saved.
    pub fn close_tab(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        self.pending_close_focus = None;
        if self.dirty_files.contains(key) {
            cx.emit(StoreEvent::CloseGuard(vec![key.clone()]));
            return;
        }
        self.close_tab_now(key, cx);
    }

    /// Closes several tabs. When any of them has unsaved changes, asks once
    /// for the whole set before closing any of them. `focus` becomes active
    /// when the active tab was among the closed ones (the web's
    /// `fallbackPreferred`).
    pub fn close_tabs(&mut self, keys: &[TabKey], focus: Option<&TabKey>, cx: &mut Context<Self>) {
        if keys.is_empty() {
            return;
        }
        self.pending_close_focus = focus.filter(|key| !keys.contains(key)).cloned();
        if keys.iter().any(|key| self.dirty_files.contains(key)) {
            cx.emit(StoreEvent::CloseGuard(keys.to_vec()));
            return;
        }
        self.close_tabs_now(keys, cx);
    }

    /// Closes every tab except `key`; `key` becomes active when the active
    /// tab closes.
    pub fn close_other_tabs(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        let keys = self.tabs.keys_except(key);
        self.close_tabs(&keys, Some(key), cx);
    }

    /// Closes the tabs right of `key`; `key` becomes active when the active
    /// tab closes.
    pub fn close_tabs_right_of(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        let keys = self.tabs.keys_right_of(key);
        self.close_tabs(&keys, Some(key), cx);
    }

    /// Closes the tabs left of `key`; `key` becomes active when the active
    /// tab closes.
    pub fn close_tabs_left_of(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        let keys = self.tabs.keys_left_of(key);
        self.close_tabs(&keys, Some(key), cx);
    }

    /// Closes tabs without asking (the user decided, or they are clean).
    pub fn close_tabs_now(&mut self, keys: &[TabKey], cx: &mut Context<Self>) {
        let focus = self.pending_close_focus.take();
        let active_closed = self
            .tabs
            .active()
            .is_some_and(|active| keys.contains(active));
        for key in keys {
            self.close_tab_now(key, cx);
        }
        if active_closed
            && let Some(focus) = focus
            && !keys.contains(&focus)
            && self.tabs.position(&focus).is_some()
        {
            self.tabs.activate(&focus);
            self.mark_active_seen();
            self.persist_tabs(cx);
            cx.notify();
        }
    }

    pub fn is_file_dirty(&self, key: &TabKey) -> bool {
        self.dirty_files.contains(key)
    }

    /// Records whether a file tab has unsaved changes.
    pub fn set_file_dirty(&mut self, key: &TabKey, dirty: bool, cx: &mut Context<Self>) {
        let changed = if dirty {
            self.dirty_files.insert(key.clone())
        } else {
            self.dirty_files.remove(key)
        };
        if changed {
            // Edited text is work to keep.
            if dirty {
                self.tabs.keep_file(key);
            }
            cx.notify();
        }
    }

    /// File tabs with unsaved changes, in any project.
    pub fn dirty_file_keys(&self) -> Vec<TabKey> {
        self.dirty_files.iter().cloned().collect()
    }

    /// Opens a file of the selected project in a tab (at `line`), or
    /// activates its tab.
    pub fn open_file(&mut self, path: &str, line: Option<u32>, cx: &mut Context<Self>) {
        let Some(project) = self.selected_project.clone() else {
            return;
        };
        let file = crate::tabs::FileTab::new(project, path, line);
        let key = TabKey::File(file.id());
        self.tabs.open_file(file);
        self.mark_active_seen();
        self.persist_tabs(cx);
        cx.emit(StoreEvent::FileOpened { key, line });
        cx.notify();
    }

    /// Opens a file as a preview tab (a single click): it replaces the
    /// previous preview, and an already open file only gets focus.
    pub fn open_file_preview(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(project) = self.selected_project.clone() else {
            return;
        };
        let file = crate::tabs::FileTab::new(project, path, None).previewing();
        let key = TabKey::File(file.id());
        self.tabs.open_file(file);
        self.mark_active_seen();
        self.persist_tabs(cx);
        cx.emit(StoreEvent::FileOpened { key, line: None });
        cx.notify();
    }

    /// Turns a preview file tab into a normal tab.
    pub fn keep_file(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        if self.tabs.keep_file(key) {
            cx.notify();
        }
    }

    /// Stores the view a file tab was switched to.
    pub fn set_file_display(
        &mut self,
        key: &TabKey,
        display: crate::files::kind::DisplayMode,
        cx: &mut Context<Self>,
    ) {
        if self.tabs.set_file_display(key, display) {
            self.persist_tabs(cx);
            cx.notify();
        }
    }

    fn close_tab_now(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        self.dirty_files.remove(key);
        match key {
            TabKey::Conversation(id) => self.close_conversation(id, cx),
            TabKey::Draft(id) => {
                if self.tabs.close(key).is_some() {
                    cx.emit(StoreEvent::DraftClosed(id.clone()));
                    self.mark_active_seen();
                    self.persist_tabs(cx);
                    cx.notify();
                }
            }
            TabKey::Diagram(_)
            | TabKey::LaunchOutput(_)
            | TabKey::Command(_)
            | TabKey::GitDiff(_)
            | TabKey::File(_)
            | TabKey::Compare(_)
            | TabKey::PullRequest(_)
            | TabKey::RequestPreview(_) => {
                if self.tabs.close(key).is_some() {
                    self.mark_active_seen();
                    self.persist_tabs(cx);
                    cx.notify();
                }
            }
        }
    }

    /// Opens (or refreshes) a next-request preview tab of its project and
    /// activates it.
    pub fn open_request_preview(&mut self, preview: RequestPreviewTab, cx: &mut Context<Self>) {
        let project_id = preview.project_id.clone();
        if self.selected_project.as_deref() != Some(project_id.as_str())
            && self.project(&project_id).is_some()
        {
            self.visit(&project_id, cx);
            self.selected_project = Some(project_id.clone());
            self.tabs.select_project(&project_id);
            self.show_session(cx);
        }
        self.tabs.open_request_preview(preview);
        cx.notify();
    }

    /// Switches a request preview between its system prompt and tools;
    /// `false` when nothing changed.
    pub fn set_request_preview_section(
        &mut self,
        id: &str,
        section: PreviewSection,
        cx: &mut Context<Self>,
    ) -> bool {
        let changed = self.tabs.set_request_preview_section(id, section);
        if changed {
            cx.notify();
        }
        changed
    }

    /// Opens a Mermaid diagram in a tab of the current project, or activates
    /// its tab if already open.
    pub fn open_diagram(&mut self, source: &str, cx: &mut Context<Self>) {
        let title = crate::mermaid::title(source);
        self.tabs
            .open_diagram(crate::tabs::DiagramTab::new(title, source.to_string()));
        self.persist_tabs(cx);
        cx.notify();
    }

    fn mark_active_seen(&mut self) {
        if let Some(id) = self.tabs.active_conversation() {
            self.unseen.remove(id);
        }
    }

    /// The conversation's indicator, with an unseen result shown as
    /// [`Indicator::ResultReady`].
    pub fn indicator(&self, summary: &ConversationSummary) -> crate::activity::Indicator {
        crate::activity::Indicator::of(summary).with_unseen(self.unseen.contains(&summary.id))
    }

    /// Opens a conversation in a tab, or activates its tab if already open.
    pub fn open_conversation(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        if let Some(project_id) = self
            .summary(&conversation_id)
            .map(|s| s.project_id.clone())
            .filter(|p| self.selected_project.as_deref() != Some(p.as_str()))
        {
            self.visit(&project_id, cx);
            self.selected_project = Some(project_id.clone());
            self.tabs.select_project(&project_id);
            self.show_session(cx);
        }
        self.unseen.remove(&conversation_id);
        self.tabs.open_conversation(&conversation_id);
        self.ensure_thread(&conversation_id, cx);
        self.persist_tabs(cx);
        cx.notify();
    }

    /// The conversation on screen: the sub-agent the active tab shows, else
    /// the tab's own.
    pub fn viewed_conversation(&self) -> Option<&str> {
        let lead = self.active_conversation()?;
        Some(self.agent_views.viewed(lead).unwrap_or(lead))
    }

    /// The tab's lead while one of its sub-agents is on screen.
    pub fn viewing_agent(&self) -> Option<&str> {
        let lead = self.active_conversation()?;
        self.agent_views.viewed(lead).map(|_| lead)
    }

    /// The conversation `id` was spawned by, from its summary or the thread
    /// that lists it as a child.
    fn parent_of(&self, id: &str, cx: &gpui::App) -> Option<String> {
        self.summary(id)
            .and_then(|s| s.parent_conversation_id.clone())
            .or_else(|| {
                self.threads
                    .iter()
                    .map(|t| t.read(cx))
                    .find(|t| t.children.iter().any(|c| c.id == id))
                    .map(|t| t.id.clone())
            })
    }

    /// Opens a sub-agent in the tab of its lead (the web's `viewAgent`),
    /// opening that tab if needed. A sub-agent that is itself an open tab
    /// activates that tab. The lead's own id returns to the lead.
    pub fn open_agent(&mut self, id: String, cx: &mut Context<Self>) {
        let tab_open = self
            .tabs
            .items()
            .iter()
            .any(|t| matches!(t, crate::tabs::Tab::Conversation(c) if *c == id));
        let lead = crate::agent_view::root_of(&id, |c| self.parent_of(c, cx));
        if tab_open || lead == id {
            self.open_conversation(id.clone(), cx);
            // Opening a lead (Back in the agents list) shows its own transcript.
            if let Some(agent) = self.agent_views.back(&id) {
                self.drop_agent_thread(&agent, cx);
            }
            return;
        }
        self.open_conversation(lead.clone(), cx);
        if let Some(previous) = self.agent_views.show(&lead, &id) {
            self.drop_agent_thread(&previous, cx);
        }
        self.ensure_thread(&id, cx);
        cx.notify();
    }

    /// Returns the active tab to its lead conversation.
    pub fn leave_agent(&mut self, cx: &mut Context<Self>) {
        let Some(lead) = self.active_conversation().map(str::to_string) else {
            return;
        };
        if let Some(agent) = self.agent_views.back(&lead) {
            self.drop_agent_thread(&agent, cx);
            cx.notify();
        }
    }

    /// Releases a sub-agent's thread once no tab shows or holds it.
    fn drop_agent_thread(&mut self, agent: &str, cx: &mut Context<Self>) {
        let held = self.agent_views.is_viewed(agent)
            || self
                .tabs
                .items()
                .iter()
                .any(|t| matches!(t, crate::tabs::Tab::Conversation(c) if c == agent));
        if !held {
            self.threads.retain(|t| t.read(cx).id != agent);
            self.subscribe(cx);
        }
    }

    fn ensure_thread(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        if self.thread_for(conversation_id, cx).is_none() {
            let thread = cx.new(|_| Thread::new(conversation_id.to_string()));
            self.threads.push(thread.clone());
            self.load_thread(thread, cx);
        }
    }

    /// The draft's first message created `conversation_id`: it takes the
    /// draft's place in the strip, and the draft's saved text.
    fn promote_draft(&mut self, draft_id: &str, conversation_id: &str, cx: &mut Context<Self>) {
        let Some(draft) = self.tabs.draft(draft_id).cloned() else {
            return self.open_conversation(conversation_id.to_string(), cx);
        };
        crate::composer::drafts::rename(
            &Target::Draft {
                id: draft.id.clone(),
                project_id: draft.project_id,
            },
            &Target::Conversation(conversation_id.to_string()),
            cx,
        );
        self.tabs.promote(draft_id, conversation_id);
        self.persist_tabs(cx);
        self.ensure_thread(conversation_id, cx);
        self.unseen.remove(conversation_id);
        cx.emit(StoreEvent::DraftClosed(draft_id.to_string()));
        cx.notify();
    }

    /// Closes a conversation tab; the neighbour to the right (else left)
    /// becomes active.
    pub fn close_conversation(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        self.tabs.close_conversation_everywhere(conversation_id);
        if let Some(agent) = self.agent_views.back(conversation_id) {
            self.drop_agent_thread(&agent, cx);
        }
        self.threads.retain(|t| t.read(cx).id != conversation_id);
        self.mark_active_seen();
        self.persist_tabs(cx);
        self.subscribe(cx);
        cx.notify();
    }

    /// Opens a pull request in a centre tab of the current project, or
    /// activates its tab.
    pub fn open_pull_request(&mut self, repo: &str, number: u64, cx: &mut Context<Self>) {
        self.tabs.open_pull_request(crate::tabs::PullRequestTab {
            repo: repo.to_string(),
            number,
        });
        self.mark_active_seen();
        self.persist_tabs(cx);
        cx.notify();
    }

    /// Opens a file's diff in a centre tab of the current project, or
    /// activates its tab.
    pub fn open_git_diff(&mut self, diff: crate::git_diff::GitDiffTab, cx: &mut Context<Self>) {
        self.tabs.open_git_diff(diff);
        self.mark_active_seen();
        self.persist_tabs(cx);
        cx.notify();
    }

    /// Opens the disk-against-draft comparison of an open file tab in a
    /// centre tab, or activates it.
    pub fn open_compare(&mut self, compare: crate::tabs::CompareTab, cx: &mut Context<Self>) {
        self.tabs.open_compare(compare);
        self.mark_active_seen();
        self.persist_tabs(cx);
        cx.notify();
    }

    /// Opens a launch run's output in a centre tab (one tab per launch
    /// entry: the saved launch, or the restart chain), showing that run, or
    /// activates the tab. A run the model does not know yet is read from the
    /// daemon first.
    pub fn open_launch_output(&mut self, launch_id: &str, cx: &mut Context<Self>) {
        if let Some(run) = self.launches.read(cx).launch(launch_id).cloned() {
            return self.open_launch_run(&run, cx);
        }
        let workbench = self.workbench.clone();
        let params = serde_json::json!({ "launchId": launch_id });
        cx.spawn(async move |this, cx| {
            let result = workbench
                .request_json::<nerve_client::contracts::operations::LaunchGet>(params)
                .await;
            let run = result
                .ok()
                .and_then(|v| serde_json::from_value(v["launch"].clone()).ok());
            let _ = this.update(cx, |this, cx| match run {
                Some(run) => {
                    this.launches.update(cx, |m, cx| m.refresh_launches(cx));
                    this.open_launch_run(&run, cx);
                }
                None => log::debug!("launch.get: no such launch"),
            });
        })
        .detach();
    }

    /// Opens a background command's output tab, activating it, or falls back
    /// to a launch of the same id (`openTaskFromNotice` on the web).
    pub fn open_task(&mut self, id: &str, cx: &mut Context<Self>) {
        let bash = self.async_bash.get(id).cloned().or_else(|| {
            self.threads.iter().find_map(|thread| {
                thread
                    .read(cx)
                    .async_bash
                    .iter()
                    .find(|b| b.id == id)
                    .cloned()
            })
        });
        let Some(bash) = bash else {
            return self.open_launch_output(id, cx);
        };
        self.open_command(&bash, cx);
    }

    /// Opens a background command's output tab in its conversation's project
    /// (unless already open) and activates it.
    pub fn open_command(&mut self, bash: &AsyncBash, cx: &mut Context<Self>) {
        self.async_bash.insert(bash.id.clone(), bash.clone());
        if let Some(project_id) = self.project_of_conversation(&bash.conversation_id)
            && self.selected_project.as_deref() != Some(project_id.as_str())
        {
            self.visit(&project_id, cx);
            self.selected_project = Some(project_id.clone());
            self.tabs.select_project(&project_id);
            self.show_session(cx);
        }
        self.tabs.open_command(CommandTab {
            id: bash.id.clone(),
            conversation_id: bash.conversation_id.clone(),
            command: bash.command.clone(),
        });
        self.mark_active_seen();
        self.persist_tabs(cx);
        cx.notify();
    }

    fn project_of_conversation(&self, conversation_id: &str) -> Option<String> {
        self.conversations
            .iter()
            .find(|(_, list)| list.iter().any(|c| c.id == conversation_id))
            .map(|(project, _)| project.clone())
    }

    /// [`Store::open_launch_output`] for a run already at hand.
    pub fn open_launch_run(
        &mut self,
        run: &crate::launches::types::LaunchRecord,
        cx: &mut Context<Self>,
    ) {
        if let Some(project_id) = run
            .project_id
            .clone()
            .filter(|p| self.selected_project.as_deref() != Some(p.as_str()))
            .filter(|p| self.project(p).is_some())
        {
            self.visit(&project_id, cx);
            self.selected_project = Some(project_id.clone());
            self.tabs.select_project(&project_id);
            self.show_session(cx);
        }
        let entry = crate::launch_output::entry::entry_id(run);
        self.tabs.open_launch_output(&entry, Some(run.id.clone()));
        self.launches
            .update(cx, |m, cx| m.set_active_launch(Some(run.id.clone()), cx));
        self.mark_active_seen();
        self.persist_tabs(cx);
        cx.notify();
    }

    /// Makes a launch tab show another run of its entry.
    pub fn show_launch_run(&mut self, entry: &str, run_id: &str, cx: &mut Context<Self>) {
        self.tabs.show_launch_run(entry, run_id);
        self.launches.update(cx, |m, cx| {
            m.set_active_launch(Some(run_id.to_string()), cx)
        });
        cx.notify();
    }

    /// Moves a tab to `to` (an index in the current order).
    pub fn move_tab(&mut self, key: &TabKey, to: usize, cx: &mut Context<Self>) {
        self.tabs.move_tab(key, to);
        self.persist_tabs(cx);
        cx.notify();
    }

    /// Moves a tab one slot left (`delta` −1) or right (+1).
    pub fn shift_tab(&mut self, key: &TabKey, delta: isize, cx: &mut Context<Self>) {
        if self.tabs.shift_tab(key, delta) {
            self.persist_tabs(cx);
            cx.notify();
        }
    }

    /// Fetches snapshot and full history, then subscribes from the snapshot's sequence.
    fn load_thread(&mut self, thread: Entity<Thread>, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let id = thread.read(cx).id.clone();
        let generation = thread.update(cx, |t, _| {
            t.generation += 1;
            t.generation
        });
        let timing = LoadTiming::start();
        cx.spawn(async move |this, cx| {
            let mut timing = timing;
            let loaded = async {
                let snapshot = client
                    .request::<ConversationGetSnapshot>(&ConversationGetSnapshotParams {
                        conversation_id: id.clone(),
                    })
                    .await?;
                timing.snapshot_fetched();
                let mut history: Vec<ConversationEvent> = Vec::new();
                let mut before = None;
                loop {
                    let page = client
                        .request::<ConversationGetHistory>(&ConversationGetHistoryParams {
                            conversation_id: id.clone(),
                            before_event_id: before.clone(),
                            limit: NonZeroU64::new(500).unwrap(),
                        })
                        .await?
                        .0;
                    let done = page.len() < 500;
                    before = page.last().map(event_id);
                    history.extend(page);
                    if done {
                        break;
                    }
                }
                timing.history_fetched(history.len());
                Ok::<_, nerve_client::ClientError>((snapshot, history))
            }
            .await;
            let _ = this.update(cx, |store, cx| {
                let mut subscribe = false;
                let status = store.summary(&id).map(|c| c.status);
                let mut loaded_bash = None;
                let thread_id = id.clone();
                thread.update(cx, |t, cx| {
                    if t.generation != generation {
                        return;
                    }
                    match loaded {
                        Ok((snapshot, history)) => {
                            let transcript = Transcript::loaded(
                                history,
                                snapshot.conversation.head_event_id.clone(),
                                snapshot.tool_calls,
                            );
                            timing.reduced(transcript.len());
                            t.load_timing = Some(timing);
                            t.transcript = transcript;
                            t.queue = snapshot.queue;
                            let async_bash = snapshot.async_bash;
                            t.async_bash = async_bash.clone();
                            loaded_bash = Some(async_bash);
                            t.children = snapshot.children;
                            t.working_directory = snapshot.config.working_directory;
                            t.compaction = snapshot.compaction;
                            t.processed_seq = snapshot.last_sequence;
                            t.loaded = true;
                            t.error = None;
                            t.sync_run(status, cx);
                            subscribe = true;
                        }
                        Err(e) => t.error = Some(e.to_string()),
                    }
                    cx.notify();
                });
                if let Some(async_bash) = loaded_bash {
                    store
                        .async_bash
                        .retain(|_, b| b.conversation_id != thread_id);
                    for bash in &async_bash {
                        store.async_bash.insert(bash.id.clone(), bash.clone());
                    }
                    cx.emit(StoreEvent::AsyncBashChanged {
                        conversation_id: thread_id.clone(),
                        async_bash,
                    });
                }
                if subscribe {
                    store.subscribe(cx);
                }
            });
        })
        .detach();
    }

    /// The server's subscription model is a full set: every open thread.
    fn subscribe(&self, cx: &gpui::App) {
        let cursors = self
            .threads
            .iter()
            .map(|t| t.read(cx))
            .filter(|t| t.loaded)
            .map(|t| StreamCursor {
                stream: conversation_stream(&t.id),
                processed_seq: t.processed_seq,
            })
            .collect();
        self.client.subscribe(cursors);
    }

    /// Sends a prompt to the open conversation (queued for the next turn while
    /// it runs), or, from a draft tab, creates the conversation with the
    /// draft's settings and sends it there. The conversation replaces the draft
    /// tab; when creating fails the draft stays for a retry.
    pub fn submit(
        &mut self,
        text: String,
        launch: Option<crate::composer::state::DraftLaunch>,
        cx: &mut Context<Self>,
    ) -> bool {
        let text = text.trim().to_string();
        if text.is_empty() || self.sending || self.connection != Connection::Connected {
            return false;
        }
        let (existing, draft) = match self.tabs.active() {
            Some(TabKey::Conversation(id)) => (Some(id.clone()), None),
            Some(TabKey::Draft(id)) => (None, self.tabs.draft(id).cloned()),
            Some(
                TabKey::Diagram(_)
                | TabKey::LaunchOutput(_)
                | TabKey::Command(_)
                | TabKey::GitDiff(_)
                | TabKey::File(_)
                | TabKey::Compare(_)
                | TabKey::PullRequest(_)
                | TabKey::RequestPreview(_),
            )
            | None => return false,
        };
        if existing.is_none() && draft.is_none() {
            return false;
        }
        self.sending = true;
        self.error = None;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = async {
                let conversation_id = match existing {
                    Some(id) => id,
                    None => {
                        let draft = draft.clone().expect("a draft tab");
                        let project_id = draft.project_id.clone();
                        let id = create_id("conv");
                        let launch =
                            launch.unwrap_or_else(|| crate::composer::state::DraftLaunch {
                                overrides: serde_json::json!({}),
                                profile: None,
                            });
                        let overrides = serde_json::from_value(launch.overrides)
                            .map_err(|e| nerve_client::ClientError::Decode(e.to_string()))?;
                        let working_directory = this
                            .read_with(cx, |s, _| {
                                s.project(&project_id).map(|p| p.directory.clone())
                            })
                            .ok()
                            .flatten();
                        client
                            .request::<ConversationCreate>(&ConversationCreateParams {
                                id: id.clone(),
                                project_id,
                                title: "New Conversation".into(),
                                config: ConversationCreateParamsConfig {
                                    instructions: None,
                                    system_prompt: None,
                                    working_directory,
                                },
                                overrides: Some(overrides),
                                agent_profile: launch.profile.map(|(name, digest)| {
                                    ConversationCreateParamsAgentProfile { name, digest }
                                }),
                                parent_conversation_id: None,
                            })
                            .await?;
                        let _ = this.update(cx, |s, cx| {
                            s.promote_draft(&draft.id, &id, cx);
                        });
                        id
                    }
                };
                client
                    .request::<InputSubmit>(&InputSubmitParams {
                        conversation_id: conversation_id.clone(),
                        input_id: create_id("input"),
                        text,
                        source: InputSubmitParamsSource::User,
                        delivery_target: None,
                        sender_conversation_id: None,
                        target_execution_id: None,
                        wake_when_idle: None,
                    })
                    .await?;
                Ok::<_, nerve_client::ClientError>(conversation_id)
            }
            .await;
            let from_draft = draft.is_some();
            let _ = this.update(cx, |s, cx| {
                s.sending = false;
                match result {
                    Ok(conversation_id) if from_draft => {
                        cx.emit(StoreEvent::DraftSent { conversation_id })
                    }
                    Ok(_) => {}
                    Err(e) => s.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    /// Runs `request` in the background and shows its error, if any.
    fn run(
        &mut self,
        what: &'static str,
        request: impl std::future::Future<Output = Result<(), nerve_client::ClientError>> + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            if let Err(e) = request.await {
                let _ = this.update(cx, |s, cx| {
                    s.error = Some(format!("{what}: {e}"));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Pins, completes, renames or clears a conversation's status; the list
    /// updates from the `conversation.changed` notice that follows.
    pub fn update_conversation(
        &mut self,
        conversation_id: String,
        patch: ConversationUpdateParamsPatch,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        self.run(
            "Could not update the conversation",
            async move {
                client
                    .request::<ConversationUpdate>(&ConversationUpdateParams {
                        conversation_id,
                        patch,
                    })
                    .await
                    .map(drop)
            },
            cx,
        );
    }

    /// Deletes a conversation; the list and tabs update from the
    /// `conversation.deleted` notice.
    pub fn delete_conversation(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.run(
            "Could not delete the conversation",
            async move {
                client
                    .request::<ConversationDelete>(&ConversationGetSnapshotParams {
                        conversation_id,
                    })
                    .await
                    .map(drop)
            },
            cx,
        );
    }

    /// Removes a project from Nerve; its conversations are deleted with it,
    /// while files on disk stay. Once the daemon confirms, the project's tabs
    /// and state are dropped and another project is selected when it was the
    /// current one.
    pub fn delete_project(&mut self, project_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .request::<ProjectDelete>(&ProjectDeleteParams {
                    project_id: project_id.clone(),
                })
                .await;
            let _ = this.update(cx, |s, cx| match result {
                Ok(_) => s.project_removed(&project_id, cx),
                Err(e) => {
                    s.error = Some(format!("Could not remove the project: {e}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Applies a removed project to the store: its conversations, tabs and
    /// drafts go, and the selection moves when it was the current project.
    fn project_removed(&mut self, project_id: &str, cx: &mut Context<Self>) {
        let mut ids = self.tabs.conversations_of(project_id);
        if let Some(list) = self.conversations.remove(project_id) {
            ids.extend(list.into_iter().map(|c| c.id));
        }
        for id in ids {
            self.close_conversation(&id, cx);
        }
        self.tabs.remove_project(project_id);
        self.projects.retain(|p| p.id != project_id);
        let live: HashSet<String> = self
            .conversations
            .values()
            .flatten()
            .map(|c| c.id.clone())
            .collect();
        self.async_bash
            .retain(|_, bash| live.contains(&bash.conversation_id));
        if self.selected_project.as_deref() == Some(project_id) {
            self.selected_project = self.default_project(&self.projects);
            if let Some(id) = self.selected_project.clone() {
                self.select_project(id, cx);
            } else {
                self.show_session(cx);
                cx.notify();
            }
        } else {
            self.persist_tabs(cx);
            cx.notify();
        }
    }

    /// Deletes `ids` one by one (the Clean up dialog), skipping any that are
    /// busy by the time their turn comes.
    pub fn delete_conversations(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            for conversation_id in ids {
                let busy = this
                    .update(cx, |s, _| {
                        s.summary(&conversation_id).is_some_and(|c| {
                            matches!(
                                c.status,
                                ConversationSummaryStatus::Running
                                    | ConversationSummaryStatus::Waiting
                            ) || c.pending_work
                        })
                    })
                    .unwrap_or(true);
                if busy {
                    continue;
                }
                if let Err(e) = client
                    .request::<ConversationDelete>(&ConversationGetSnapshotParams {
                        conversation_id,
                    })
                    .await
                {
                    let _ = this.update(cx, |s, cx| {
                        s.error = Some(format!("Could not clean up conversations: {e}"));
                        cx.notify();
                    });
                    return;
                }
            }
        })
        .detach();
    }

    /// Interrupts the running turn and delivers the queued prompts now.
    pub fn force_push(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.run(
            "Could not send now",
            async move {
                client
                    .request::<ConversationForcePush>(&ConversationGetSnapshotParams {
                        conversation_id,
                    })
                    .await
                    .map(drop)
            },
            cx,
        );
    }

    /// Withdraws a queued prompt.
    pub fn cancel_input(&mut self, input_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.run(
            "Could not discard the queued prompt",
            async move {
                client
                    .request::<InputCancel>(&InputCancelParams { input_id })
                    .await
                    .map(drop)
            },
            cx,
        );
    }

    /// Withdraws a queued prompt and returns its text for the composer
    /// ("Cancel & Edit"; the web's `moveInputToComposer`).
    pub fn edit_queued(
        &mut self,
        conversation_id: &str,
        input_id: &str,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let thread = self.thread_for(conversation_id, cx)?;
        let text = thread
            .read(cx)
            .queue
            .iter()
            .find(|q| q.input_id == input_id)
            .and_then(|q| match &q.content {
                nerve_client::contracts::QueuedInputContent::Variant0(text) => Some(text.clone()),
                _ => None,
            })?;
        self.cancel_input(input_id.to_string(), cx);
        Some(text)
    }

    /// Summarises the conversation to free context.
    pub fn compact(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.run(
            "Could not compact",
            async move {
                client
                    .request::<ConversationCompact>(&ConversationGetSnapshotParams {
                        conversation_id,
                    })
                    .await
                    .map(drop)
            },
            cx,
        );
    }

    /// Resumes a run that stopped before finishing ("Continue").
    pub fn continue_run(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.run(
            "Could not continue",
            async move {
                client
                    .request::<ConversationContinue>(&ConversationGetSnapshotParams {
                        conversation_id,
                    })
                    .await
                    .map(drop)
            },
            cx,
        );
    }

    /// Abandons a stalled provider request and asks again ("Retry response").
    pub fn retry_response(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.run(
            "Could not retry the response",
            async move {
                client
                    .request::<ConversationRetryResponse>(&ConversationGetSnapshotParams {
                        conversation_id,
                    })
                    .await
                    .map(drop)
            },
            cx,
        );
    }

    /// Cancels a running compaction.
    pub fn cancel_compaction(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.run(
            "Could not cancel compaction",
            async move {
                client
                    .request::<ConversationCancelCompaction>(&ConversationGetSnapshotParams {
                        conversation_id,
                    })
                    .await
                    .map(drop)
            },
            cx,
        );
    }

    /// Stops a background command.
    pub fn cancel_async_bash(&mut self, bash_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.run(
            "Could not stop the command",
            async move {
                client
                    .request::<AsyncBashCancel>(&AsyncBashCancelParams { bash_id })
                    .await
                    .map(drop)
            },
            cx,
        );
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(conversation_id) = self.viewed_conversation().map(str::to_string) else {
            return;
        };
        let client = self.client.clone();
        // The activity row says "Stopping…" until the status leaves running.
        self.update_thread(&conversation_id, cx, |t| t.stopping = true);
        self.sync_run(&conversation_id, cx);
        let stopped = conversation_id.clone();
        cx.spawn(async move |this, cx| {
            if let Err(e) = client
                .request::<ConversationStop>(&ConversationStopParams { conversation_id })
                .await
            {
                let _ = this.update(cx, |s, cx| {
                    s.error = Some(e.to_string());
                    s.update_thread(&stopped, cx, |t| t.stopping = false);
                    s.sync_run(&stopped, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Moves the conversation's head ("Rewind to here"; `None` before the
    /// first event). The `conversation.head` notice then reloads the
    /// transcript for the new branch.
    pub fn select_head(
        &mut self,
        conversation_id: String,
        event_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        self.run(
            "Could not rewind",
            async move {
                client
                    .request::<ConversationSelectHead>(&ConversationSelectHeadParams {
                        conversation_id,
                        event_id,
                    })
                    .await
                    .map(drop)
            },
            cx,
        );
    }

    /// Sends an edited message: rewinds to the event before the edited one,
    /// then submits the new text there (the web's `ComposerSession.submit`
    /// with an edit target). False when it cannot be sent now.
    pub fn submit_edit(
        &mut self,
        conversation_id: String,
        previous_event_id: Option<String>,
        text: String,
        cx: &mut Context<Self>,
    ) -> bool {
        let text = text.trim().to_string();
        if text.is_empty() || self.sending || self.connection != Connection::Connected {
            return false;
        }
        self.sending = true;
        self.error = None;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = async {
                client
                    .request::<ConversationSelectHead>(&ConversationSelectHeadParams {
                        conversation_id: conversation_id.clone(),
                        event_id: previous_event_id,
                    })
                    .await?;
                client
                    .request::<InputSubmit>(&InputSubmitParams {
                        conversation_id: conversation_id.clone(),
                        input_id: create_id("input"),
                        text,
                        source: InputSubmitParamsSource::User,
                        delivery_target: None,
                        sender_conversation_id: None,
                        target_execution_id: None,
                        wake_when_idle: None,
                    })
                    .await?;
                Ok::<_, nerve_client::ClientError>(())
            }
            .await;
            let _ = this.update(cx, |s, cx| {
                s.sending = false;
                if let Err(e) = result {
                    s.error = Some(format!("Could not send the edited message: {e}"));
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    /// Forks the conversation at `event_id` into a new one ("Fork from
    /// here"). The new conversation opens if its source is still in view;
    /// otherwise the status bar offers it. Ignored while the same source is
    /// forking.
    pub fn fork(&mut self, conversation_id: String, event_id: String, cx: &mut Context<Self>) {
        if !self.forking.insert(conversation_id.clone()) {
            return;
        }
        let client = self.client.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = client
                .request::<ConversationFork>(&ConversationForkParams {
                    conversation_id: conversation_id.clone(),
                    event_id,
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.forking.remove(&conversation_id);
                match result {
                    Ok(snapshot) => {
                        let id = snapshot.conversation.id.clone();
                        let title = snapshot.conversation.title.clone();
                        if s.active_conversation() == Some(conversation_id.as_str()) {
                            s.open_conversation(id, cx);
                        } else {
                            s.show_forked(id, title, cx);
                        }
                    }
                    Err(e) => s.error = Some(format!("Could not fork: {e}")),
                }
                // The new conversation's summary arrives with its
                // `conversation.changed` notice.
                cx.notify();
            });
        })
        .detach();
    }

    /// Offers a finished fork in the status bar for a while.
    fn show_forked(&mut self, id: String, title: String, cx: &mut Context<Self>) {
        self.forked = Some((id, title));
        self.forked_clear = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FORKED_OFFER).await;
            let _ = this.update(cx, |s, cx| {
                s.forked = None;
                cx.notify();
            });
        }));
    }

    /// Opens the fork the status bar offers.
    pub fn open_forked(&mut self, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.forked.take() {
            self.forked_clear = None;
            self.open_conversation(id, cx);
        }
    }

    /// Rewinding, editing and forking wait while the conversation has work
    /// that could be stopped (its run, background commands, sub-agents) or a
    /// fork in flight (the web's `rewindLocked`).
    pub fn rewind_locked(&self, conversation_id: &str, cx: &gpui::App) -> bool {
        let active = |status: ConversationSummaryStatus| {
            matches!(
                status,
                ConversationSummaryStatus::Running | ConversationSummaryStatus::Waiting
            )
        };
        if self.forking.contains(conversation_id)
            || self
                .summary(conversation_id)
                .is_some_and(|c| active(c.status))
        {
            return true;
        }
        self.thread_for(conversation_id, cx).is_some_and(|thread| {
            let thread = thread.read(cx);
            thread
                .async_bash
                .iter()
                .any(|b| b.status == nerve_client::contracts::AsyncBashStatus::Running)
                || thread
                    .children
                    .iter()
                    .any(|child| active(child.status) || child.pending_work)
        })
    }

    /// Whether the open conversation is running (or waiting on a tool/sub-agent).
    pub fn is_busy(&self, _cx: &gpui::App) -> bool {
        self.viewed_conversation()
            .map(str::to_string)
            .and_then(|id| self.summary(&id))
            .is_some_and(|c| {
                matches!(
                    c.status,
                    ConversationSummaryStatus::Running | ConversationSummaryStatus::Waiting
                )
            })
    }

    /// Whether Stop has anything to stop on the conversation on screen: its
    /// own turn, its running background commands, or a sub-agent's work. An
    /// idle conversation waiting on those still wakes when they report back
    /// (the web's `hasStoppableWork`).
    pub fn has_stoppable_work(&self, cx: &gpui::App) -> bool {
        if self.is_busy(cx) {
            return true;
        }
        let Some(thread) = self
            .viewed_conversation()
            .and_then(|id| self.thread_for(id, cx))
        else {
            return false;
        };
        let thread = thread.read(cx);
        has_stoppable_work(&thread.async_bash, &thread.children)
    }
}

/// Running background commands or sub-agents still at work (running,
/// waiting, or idle on their own background work).
pub fn has_stoppable_work(
    async_bash: &[nerve_client::contracts::AsyncBash],
    children: &[ConversationSummary],
) -> bool {
    async_bash
        .iter()
        .any(|c| c.status == nerve_client::contracts::AsyncBashStatus::Running)
        || children.iter().any(|c| {
            c.pending_work
                || matches!(
                    c.status,
                    ConversationSummaryStatus::Running | ConversationSummaryStatus::Waiting
                )
        })
}

/// An open conversation's transcript and stream cursor.
pub struct Thread {
    pub id: String,
    pub transcript: Transcript,
    pub processed_seq: u64,
    pub loaded: bool,
    pub error: Option<String>,
    /// Prompts waiting for the next turn, in order.
    pub queue: Vec<QueuedInput>,
    /// Background commands the conversation started.
    pub async_bash: Vec<AsyncBash>,
    /// Sub-agent conversations.
    pub children: Vec<ConversationSummary>,
    /// The conversation's working directory; tool cards show paths relative
    /// to it.
    pub working_directory: String,
    pub compaction: Option<CompactionOperation>,
    /// A stop request is in flight.
    pub stopping: bool,
    /// Wakes the transcript's activity row when its timers are due.
    tick_task: Option<Task<()>>,
    /// Load measurements until the first paint reports them (`NERVE_GPUI_FRAME_STATS`).
    pub load_timing: Option<LoadTiming>,
    generation: u64,
}

impl Thread {
    fn new(id: String) -> Self {
        Self {
            id,
            transcript: Transcript::default(),
            processed_seq: 0,
            loaded: false,
            error: None,
            queue: Vec::new(),
            async_bash: Vec::new(),
            children: Vec::new(),
            working_directory: String::new(),
            compaction: None,
            stopping: false,
            tick_task: None,
            load_timing: None,
            generation: 0,
        }
    }

    /// A loaded thread with a ready transcript, for the perf fixture.
    pub fn loaded(id: String, transcript: Transcript) -> Self {
        Self {
            transcript,
            loaded: true,
            ..Self::new(id)
        }
    }

    /// Hands the transcript the conversation's run and queue state: its queued
    /// prompts, compaction in flight and activity row follow from it.
    pub fn sync_run(&mut self, status: Option<ConversationSummaryStatus>, cx: &mut Context<Self>) {
        let waiting = status == Some(ConversationSummaryStatus::Waiting);
        let running = waiting || status == Some(ConversationSummaryStatus::Running);
        if !running {
            self.stopping = false;
        }
        let ctx = RunContext {
            running,
            waiting,
            stopping: self.stopping,
            queue: self.queue.clone(),
            compaction: self.compaction.clone(),
            async_bash: self.async_bash.clone(),
            children: self.children.clone(),
        };
        self.transcript.sync(ctx, now_ms());
        self.schedule_tick(cx);
        cx.notify();
    }

    /// Arms the timer for the activity row's next time-driven change.
    fn schedule_tick(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        self.tick_task = self.transcript.activity_wake(now).map(|wake| {
            let delay = std::time::Duration::from_millis((wake - now).max(1) as u64);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update(cx, |t, cx| {
                    t.transcript.tick(now_ms());
                    t.schedule_tick(cx);
                    cx.notify();
                });
            })
        });
    }

    /// Applies sequenced stream events. Returns true on a sequence gap, when
    /// the caller must reload.
    fn apply_stream(
        &mut self,
        stream: &str,
        events: Vec<StreamEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        if stream != conversation_stream(&self.id) || !self.loaded {
            return false;
        }
        for event in events {
            if event.seq <= self.processed_seq {
                continue;
            }
            if event.seq != self.processed_seq + 1 {
                log::warn!(
                    "stream gap in {stream}: {} after {}",
                    event.seq,
                    self.processed_seq
                );
                return true;
            }
            self.processed_seq = event.seq;
            if event.event_type == "conversation.event" {
                match serde_json::from_value::<ConversationEvent>(event.data) {
                    Ok(stored) => {
                        self.transcript.append(stored);
                    }
                    Err(e) => log::error!("undecodable conversation event: {e}"),
                }
            }
        }
        cx.notify();
        false
    }
}

/// Milliseconds since the epoch, for the activity row's timers.
fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn event_id(event: &ConversationEvent) -> String {
    match event {
        ConversationEvent::UserMessage { id, .. }
        | ConversationEvent::AssistantMessage { id, .. }
        | ConversationEvent::SystemEvent { id, .. }
        | ConversationEvent::Compaction { id, .. }
        | ConversationEvent::ToolCallResponse { id, .. } => id.clone(),
    }
}

/// Pinned first (newest pin first), then most recently updated.
fn sort_conversations(list: &mut [ConversationSummary]) {
    list.sort_by(|a, b| {
        b.pinned_at
            .is_some()
            .cmp(&a.pinned_at.is_some())
            .then_with(|| b.pinned_at.cmp(&a.pinned_at))
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.id.cmp(&b.id))
    });
}
