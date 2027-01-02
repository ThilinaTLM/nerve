//! The app's router and command facade. [`Hub`] owns the daemon clients, hands
//! each live event to the model it belongs to, and has the commands views call.
//!
//! It holds the handles of the models and no state that views show, so it
//! never notifies: a view observes the models it reads. State that changes on
//! its own goes in a model, not here.

use std::collections::HashSet;

use futures::StreamExt;
use gpui::{AppContext, Context, Entity, EventEmitter, Task};
use nerve_client::contracts::operations::{
    AsyncBashCancel, ConversationCompact, ConversationCreate, ConversationDelete,
    ConversationForcePush, ConversationGetHistory, ConversationGetSnapshot,
    ConversationList as ConversationListOperation, ConversationStop, ConversationUpdate,
    InputCancel, InputSubmit, ProjectCreate, ProjectDelete, ProjectList,
};
use nerve_client::contracts::operations::{
    ConversationCancelCompaction, ConversationContinue, ConversationRetryResponse,
};
use nerve_client::contracts::operations::{ConversationFork, ConversationSelectHead};
use nerve_client::contracts::{
    AgentConfigurationChangedNotice, AsyncBash, ConversationAsyncBashNotice,
    ConversationCompactionNotice, ConversationConfigNotice, ConversationDefaultsChangedNotice,
    ConversationQueueNotice,
};
use nerve_client::contracts::{
    AsyncBashCancelParams, ConversationCreateParamsAgentProfile, ConversationUpdateParams,
    ConversationUpdateParamsPatch, InputCancelParams,
};
use nerve_client::contracts::{
    ConfigurationReviewTarget, ConversationForkParams, ConversationSelectHeadParams,
};
use nerve_client::contracts::{
    ConversationChangedNotice, ConversationCreateParams, ConversationCreateParamsConfig,
    ConversationDeletedNotice, ConversationEvent, ConversationGetHistoryParams,
    ConversationGetSnapshotParams, ConversationHeadNotice, ConversationListParams,
    ConversationLiveNotice, ConversationStopParams, ConversationSummary, ConversationSummaryStatus,
    ConversationToolCallNotice, ConversationToolCallNoticeToolCall, InputSubmitParams,
    InputSubmitParamsSource, Notice, Project, ProjectCreateParams, ProjectDeleteParams,
    ProjectListParams,
};
use nerve_client::{
    Channel, Client, ClientEvent, DaemonTarget, StreamCursor, conversation_stream, create_id,
};

use crate::attention::{Attention, Delivery, Inbox, IslandModel, ProfileUpdates};
use crate::background_commands::BackgroundCommands;
use crate::composer::state::Target;
use crate::connection::{Connection, ConnectionState, OwnedDaemon};
use crate::conversation::Conversation;
use crate::extension_panels::ExtensionPanels;
use crate::files::FilesModel;
use crate::git::GitWorkspace;
use crate::github::PrModel;
use crate::github::issues::IssueModel;
use crate::launches::LaunchModel;
use crate::load_timing::LoadTiming;
use crate::local_storage::LocalStorage;
use crate::model::assign;
use crate::notes::NotesModel;
use crate::open_tabs::OpenTabs;
use crate::project_index::{ConversationList, ProjectIndex};
use crate::search::SearchModel;
use crate::send_state::SendState;
use crate::settings_target::SettingsTarget;
use crate::tabs::{
    CommandTab, DraftId, DraftTab, PreviewSection, RequestPreviewTab, SavedTabs, TabKey, Tabs,
};
use crate::templates::Templates;
use crate::transcript::older_than;

/// The tab sessions' key in [`LocalStorage`].
const TABS_KEY: &str = "tabs";

/// Events of the page shown first: fills the window, also where tool calls
/// fold into a few rows.
const FIRST_PAGE: u64 = 200;
/// Events of each further page.
const HISTORY_PAGE: u64 = 500;

/// A daemon channel's client and its events.
pub(crate) type EventChannel = (
    Client,
    futures::channel::mpsc::UnboundedReceiver<ClientEvent>,
);

pub struct Hub {
    client: Client,
    /// The daemon connection and its health.
    pub connection: Entity<ConnectionState>,
    /// The projects, the selected one and their conversations.
    pub index: Entity<ProjectIndex>,
    /// The open tabs, the sub-agents they show and their unsaved files.
    pub open: Entity<OpenTabs>,
    /// Configuration waiting for review or not working.
    pub attention: Entity<Attention>,
    /// Activities and notices, shown by the bell and the island.
    pub inbox: Entity<Inbox>,
    /// Sounds, system notifications, mute and presence.
    pub delivery: Entity<Delivery>,
    pub profile_updates: Entity<ProfileUpdates>,
    pub island: Entity<IslandModel>,
    /// The persisted sessions, kept until the project and conversation lists
    /// are known and stale tabs can be dropped; tabs are not saved before.
    pending_tabs: Option<SavedTabs>,
    /// The loaded state of the open conversation tabs.
    pub conversations: Vec<Entity<Conversation>>,
    /// Sends and forks in flight, and the last failed command.
    pub send_state: Entity<SendState>,
    /// The workbench channel: mention search, profiles, providers, prompt
    /// suggestions, dictation status.
    pub workbench: Client,
    /// The selected project's git snapshot (status bar, Git Changes).
    pub git: Entity<GitWorkspace>,
    /// Each GitHub repository's pull requests (Pull Requests panel, PR tabs).
    pub prs: Entity<PrModel>,
    pub issues: Entity<IssueModel>,
    /// Runs and saved launches (status bar, Launches panel, launch output).
    pub launches: Entity<LaunchModel>,
    /// Each visited project's prompt templates (composer, Settings).
    pub templates: Entity<Templates>,
    /// Each visited project's scratch notes, with drafts (Scratch Notes panel).
    pub notes: Entity<NotesModel>,
    /// The panels of the selected project's extensions.
    pub extension_panels: Entity<ExtensionPanels>,
    /// The selected project's directory cache and file operations.
    #[allow(dead_code)] // read by the Files panel
    pub files: Entity<FilesModel>,
    /// Search in files (Search panel).
    pub search: Entity<SearchModel>,
    /// The daemon's home, for HTTP (attachments, dictation).
    pub daemon: DaemonTarget,
    /// Background commands by id, for their output tabs.
    pub commands: Entity<BackgroundCommands>,
    /// The tab to activate when a guarded [`Hub::close_tabs`] finishes and
    /// the active tab was among the closed ones.
    pending_close_focus: Option<TabKey>,
    /// The active file tab's cursor and format, for the status bar.
    pub file_readout: Entity<Option<crate::files::pane::Readout>>,
    /// The active tab is behind something else (the phone layout's Inbox):
    /// what happens in it was not seen.
    tab_covered: bool,
    _events: Task<()>,
    _workbench_events: Task<()>,
}

/// What the composer and catalogs react to.
pub enum HubEvent {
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
    /// `open_folder` selected this project.
    FolderOpened(String),
    /// Tabs with unsaved changes were asked to close; the workspace asks
    /// the user, then calls [`Hub::close_tabs_now`].
    CloseGuard(Vec<TabKey>),
    /// Open the review dialog on these items, starting at `start`.
    OpenReview {
        targets: Vec<ConfigurationReviewTarget>,
        start: usize,
    },
    /// `completion.changed`, `agentProfiles.changed`, `transcription.changed`, …
    WorkbenchNotice {
        event_type: String,
        data: serde_json::Value,
    },
}

impl EventEmitter<HubEvent> for Hub {}
/// Client-side notices for the header notifications ([`Hub::notify`]).
impl EventEmitter<crate::notifications::LocalNotice> for Hub {}

/// The conversation channel and the daemon's address, for views that fetch
/// on demand (tool call details, result images) without holding the hub.
#[derive(Clone)]
pub struct DaemonAccess {
    pub client: Client,
    pub target: DaemonTarget,
}

impl gpui::Global for DaemonAccess {}

impl DaemonAccess {
    /// Fetches a call's stored result and what the agent saw (its tab). The caller awaits it on its own task.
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

impl Hub {
    /// `daemon` is the supervisor of the daemon this app started and its
    /// state changes.
    pub fn new(target: DaemonTarget, daemon: Option<OwnedDaemon>, cx: &mut Context<Self>) -> Self {
        let conversations = Client::connect(target.clone(), Channel::Conversations);
        let workbench = Client::connect(target.clone(), Channel::Workbench);
        Self::with_channels(target, daemon, conversations, workbench, cx)
    }

    /// A hub over already created channels; tests pass offline clients and
    /// feed the events.
    pub(crate) fn with_channels(
        target: DaemonTarget,
        daemon: Option<OwnedDaemon>,
        (client, mut events): EventChannel,
        (workbench, mut workbench_events): EventChannel,
        cx: &mut Context<Self>,
    ) -> Self {
        let connection = cx.new(|cx| ConnectionState::new(target.clone(), daemon, cx));
        cx.set_global(DaemonAccess {
            client: client.clone(),
            target: target.clone(),
        });
        let workbench_pump = cx.spawn(async move |this, cx| {
            while let Some(event) = workbench_events.next().await {
                let event = match event {
                    ClientEvent::Connected { .. } => HubEvent::WorkbenchConnected,
                    ClientEvent::Notice { event_type, data } => {
                        HubEvent::WorkbenchNotice { event_type, data }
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
                if this.update(cx, |hub, cx| hub.handle(event, cx)).is_err() {
                    break;
                }
            }
        });
        let index = cx.new(|cx| ProjectIndex::new(cx));
        cx.observe(&connection, |hub: &mut Self, connection, cx| {
            let connection = connection.read(cx);
            if let Some(home) = connection.status().map(|s| s.storage.user_home.clone()) {
                hub.index.update(cx, |index, cx| index.set_home(&home, cx));
            }
        })
        .detach();
        let send_state = cx.new(|_| SendState::default());
        let open = cx.new(|_| OpenTabs::default());
        cx.observe(&open, |hub: &mut Self, _, cx| hub.load_shown(cx))
            .detach();
        let hub = cx.entity();
        let git = cx.new(|cx| GitWorkspace::new(&hub, &index, workbench.clone(), cx));
        let files = cx.new(|cx| FilesModel::new(&hub, &index, &git, workbench.clone(), cx));
        let search = cx.new(|cx| SearchModel::new(&index, workbench.clone(), cx));
        let prs = cx.new(|cx| PrModel::new(&hub, (&index, &open), &git, workbench.clone(), cx));
        let issues =
            cx.new(|cx| IssueModel::new(&hub, (&index, &open), &git, workbench.clone(), cx));
        let launches = cx.new(|cx| LaunchModel::new(&hub, &index, workbench.clone(), cx));
        let templates = cx.new(|cx| Templates::new(&hub, workbench.clone(), cx));
        let notes = cx.new(|cx| NotesModel::new(&hub, &index, workbench.clone(), cx));
        let extension_panels =
            cx.new(|cx| ExtensionPanels::new(&hub, &index, workbench.clone(), cx));
        let attention = cx.new(|cx| {
            Attention::new(
                hub.clone(),
                client.clone(),
                workbench.clone(),
                index.clone(),
                cx,
            )
        });
        let inbox = cx.new(|cx| Inbox::new(hub.clone(), workbench.clone(), cx));
        let delivery =
            cx.new(|cx| Delivery::new(hub.clone(), workbench.clone(), index.clone(), cx));
        let profile_updates =
            cx.new(|cx| ProfileUpdates::new(hub.clone(), open.clone(), client.clone(), cx));
        let island = cx.new(|cx| {
            IslandModel::new(
                hub.clone(),
                client.clone(),
                attention.clone(),
                inbox.clone(),
                index.clone(),
                open.clone(),
                cx,
            )
        });
        Self {
            client,
            connection,
            index,
            open,
            commands: cx.new(|_| BackgroundCommands::default()),
            pending_close_focus: None,
            file_readout: cx.new(|_| None),
            pending_tabs: LocalStorage::get_own(cx, TABS_KEY),
            conversations: Vec::new(),
            send_state,
            workbench,
            git,
            prs,
            issues,
            launches,
            templates,
            notes,
            extension_panels,
            files,
            search,
            attention,
            inbox,
            delivery,
            profile_updates,
            island,
            daemon: target,
            tab_covered: false,
            _events: pump,
            _workbench_events: workbench_pump,
        }
    }

    /// Reports a failure that belongs to no conversation, in the header
    /// notifications.
    pub fn fail(
        &mut self,
        title: impl Into<String>,
        error: impl std::fmt::Display,
        cx: &mut Context<Self>,
    ) {
        self.notify(
            crate::notifications::Level::Error,
            title,
            error.to_string(),
            cx,
        );
    }

    /// Shows a failed command in the composer of the conversation or draft
    /// `id` only. One that is not open has no composer to show it, so its
    /// failure goes to the header notifications.
    fn fail_in(
        &mut self,
        id: &str,
        title: &str,
        error: impl std::fmt::Display,
        cx: &mut Context<Self>,
    ) {
        if self.conversation(id, cx).is_some() || self.tabs(cx).draft(id).is_some() {
            self.send_state
                .update(cx, |s, cx| s.set_error(id, format!("{title}: {error}"), cx));
        } else {
            self.fail(title, error, cx);
        }
    }

    /// The conversation channel's client.
    pub fn client(&self) -> Client {
        self.client.clone()
    }

    /// The conversation in the active tab, if the active tab is one.
    pub fn active_conversation<'a>(&self, cx: &'a gpui::App) -> Option<&'a str> {
        self.tabs(cx).active_conversation()
    }

    pub fn tabs<'a>(&self, cx: &'a gpui::App) -> &'a Tabs {
        self.open.read(cx).tabs()
    }

    fn update_tabs<R>(&self, cx: &mut Context<Self>, update: impl FnOnce(&mut Tabs) -> R) -> R {
        self.open
            .update(cx, |open, cx| open.update_tabs(update, cx))
    }

    fn push_log(&mut self, kind: &'static str, text: impl Into<String>) {
        tracing::debug!("{kind}: {}", text.into());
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

    pub fn selected_project<'a>(&self, cx: &'a gpui::App) -> Option<&'a str> {
        self.index.read(cx).selected()
    }

    pub fn project<'a>(&self, id: &str, cx: &'a gpui::App) -> Option<&'a Project> {
        self.index.read(cx).project(id)
    }

    /// The project's top-level conversations, in display order.
    pub fn conversations<'a>(
        &self,
        project_id: &str,
        cx: &'a gpui::App,
    ) -> &'a [ConversationSummary] {
        self.index.read(cx).conversations(project_id, cx)
    }

    /// The conversation's summary. The project lists hold only leads; a
    /// sub-agent's is with the open conversation that started it.
    pub fn summary<'a>(
        &self,
        conversation_id: &str,
        cx: &'a gpui::App,
    ) -> Option<&'a ConversationSummary> {
        self.index
            .read(cx)
            .summary(conversation_id, cx)
            .or_else(|| {
                self.conversations
                    .iter()
                    .flat_map(|c| &c.read(cx).children)
                    .find(|child| child.id == conversation_id)
            })
    }

    /// The project's conversation list, created when missing.
    fn conversation_list(
        &self,
        project_id: &str,
        cx: &mut Context<Self>,
    ) -> Entity<ConversationList> {
        if let Some(list) = self.index.read(cx).list(project_id) {
            return list.clone();
        }

        self.index
            .update(cx, |index, cx| index.list_or_insert(project_id, cx))
    }

    fn mark_seen(&self, conversation_id: &str, cx: &mut Context<Self>) {
        let index = self.index.read(cx);
        let list = index
            .project_of(conversation_id, cx)
            .and_then(|project| index.list(&project).cloned());
        if let Some(list) = list {
            list.update(cx, |list, cx| list.mark_seen(conversation_id, cx));
        }
        self.delivery
            .update(cx, |d, cx| d.seen(conversation_id, cx));
    }

    /// Whether the active tab shows `root`: itself or one of its sub-agents.
    fn viewing(&self, root: &str, cx: &gpui::App) -> bool {
        if self.tab_covered {
            return false;
        }
        [self.active_conversation(cx), self.viewed_conversation(cx)]
            .into_iter()
            .flatten()
            .any(|id| crate::agent_view::root_of(id, |c| self.parent_of(c, cx)) == root)
    }

    pub fn is_connected(&self, cx: &gpui::App) -> bool {
        self.connection.read(cx).is_connected()
    }

    fn set_connection(&self, connection: Connection, cx: &mut Context<Self>) {
        self.connection
            .update(cx, |c, cx| c.set_connection(connection, cx));
    }

    fn handle(&mut self, event: ClientEvent, cx: &mut Context<Self>) {
        nerve_ui::perf_count!(&match &event {
            ClientEvent::StreamEvents { .. } => "client.stream".to_string(),
            ClientEvent::Notice { event_type, .. } => format!("client.notice.{event_type}"),
            _ => "client.connection".to_string(),
        });
        match event {
            ClientEvent::Connecting => {
                self.push_log("client", "connecting");
                self.set_connection(Connection::Connecting, cx);
            }
            ClientEvent::Connected { .. } => {
                self.set_connection(Connection::Connected, cx);
                self.push_log("client", "connected");
                self.reload(cx);
                cx.emit(HubEvent::Connected);
            }
            ClientEvent::SignedOut { reason } => {
                self.push_log("client", format!("signed out: {reason}"));
                self.set_connection(Connection::SignedOut(reason), cx);
            }
            ClientEvent::Disconnected { reason, .. } => {
                self.push_log("client", format!("disconnected: {reason}"));
                self.set_connection(Connection::Disconnected(reason), cx);
                self.delivery.update(cx, |d, cx| d.reset(cx));
                for conversation in &self.conversations {
                    let transcript = conversation.read(cx).transcript.clone();
                    transcript.update(cx, |t, cx| t.change(cx, |t| t.clear_live()));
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
                self.handle_notice(&event_type, data, cx);
            }
            ClientEvent::StreamEvents { stream, events } => {
                self.push_log("stream", format!("{stream} +{}", events.len()));
                let conversation = self
                    .conversations
                    .iter()
                    .find(|t| conversation_stream(&t.read(cx).id) == stream)
                    .cloned();
                if let Some(conversation) = conversation {
                    let id = conversation.read(cx).id.clone();
                    let gap = conversation.update(cx, |t, cx| t.apply_stream(&stream, events, cx));
                    if gap {
                        self.load_conversation(conversation, cx);
                    } else {
                        self.sync_run(&id, cx);
                    }
                }
            }
            ClientEvent::SubscriptionUpdated(_) => (),
        }
    }

    fn handle_notice(&mut self, event_type: &str, data: serde_json::Value, cx: &mut Context<Self>) {
        fn parse<N: Notice>(data: serde_json::Value) -> Option<N> {
            serde_json::from_value(data)
                .map_err(|e| tracing::warn!("bad {} notice: {e}", N::TYPE))
                .ok()
        }
        match event_type {
            t if t == ConversationChangedNotice::TYPE => {
                let Some(notice) = parse::<ConversationChangedNotice>(data) else {
                    return;
                };
                if let Some(parent) = notice.summary.parent_conversation_id.clone() {
                    // A sub-agent: keep its parent's agent list current.
                    let id = notice.summary.id.clone();
                    self.change_conversation(&parent, cx, |c| {
                        let child = notice.summary;
                        match c.children.iter_mut().find(|c| c.id == child.id) {
                            Some(known) => assign(known, child),
                            None => {
                                c.children.push(child);
                                true
                            }
                        }
                    });
                    self.sync_run(&id, cx);
                    return;
                }
                let id = notice.summary.id.clone();
                let viewing = self.viewing(&id, cx);
                let project = self.project(&notice.project_id, cx).map(|p| p.name.clone());
                let seen = self.delivery.update(cx, |d, cx| {
                    d.observe(&notice.summary, viewing, project.as_deref(), cx)
                });
                self.conversation_list(&notice.project_id, cx)
                    .update(cx, |list, cx| list.upsert(notice.summary, seen, cx));
                // Its status is part of what the transcript's tail shows.
                self.sync_run(&id, cx);
            }
            t if t == ConversationDeletedNotice::TYPE => {
                let Some(notice) = parse::<ConversationDeletedNotice>(data) else {
                    return;
                };
                self.delivery
                    .update(cx, |d, cx| d.forget(&notice.conversation_id, cx));
                self.conversation_list(&notice.project_id, cx)
                    .update(cx, |list, cx| list.remove(&notice.conversation_id, cx));
                self.close_conversation(&notice.conversation_id, cx);
            }
            t if t == ConversationLiveNotice::TYPE => {
                let Some(notice) = parse::<ConversationLiveNotice>(data) else {
                    return;
                };
                if let Some(conversation) = self.conversation(&notice.conversation_id, cx) {
                    let transcript = conversation.read(cx).transcript.clone();
                    transcript.update(cx, |t, cx| t.apply_live(notice.delta, cx));
                }
            }
            t if t == ConversationToolCallNotice::TYPE => {
                let Some(notice) = parse::<ConversationToolCallNotice>(data) else {
                    return;
                };
                if let Some(conversation) = self.conversation(&notice.conversation_id, cx) {
                    conversation.update(cx, |c, cx| {
                        c.change_transcript(cx, |t| match notice.tool_call {
                            ConversationToolCallNoticeToolCall::Variant0(call) => {
                                t.set_tool_state(call)
                            }
                            ConversationToolCallNoticeToolCall::Variant1(removed) => {
                                t.remove_tool_state(&removed.id)
                            }
                        })
                    });
                    self.sync_run(&notice.conversation_id, cx);
                }
            }
            t if t == ConversationQueueNotice::TYPE => {
                let Some(notice) = parse::<ConversationQueueNotice>(data) else {
                    return;
                };
                self.change_conversation(&notice.conversation_id, cx, |c| {
                    assign(&mut c.queue, notice.queue)
                });
            }
            t if t == ConversationAsyncBashNotice::TYPE => {
                let Some(notice) = parse::<ConversationAsyncBashNotice>(data) else {
                    return;
                };
                let conversation_id = notice.conversation_id;
                let async_bash = notice.async_bash;
                self.commands.update(cx, |c, cx| c.merge(&async_bash, cx));
                self.change_conversation(&conversation_id, cx, |c| {
                    assign(&mut c.async_bash, async_bash)
                });
            }
            t if t == ConversationCompactionNotice::TYPE => {
                let Some(notice) = parse::<ConversationCompactionNotice>(data) else {
                    return;
                };
                self.change_conversation(&notice.conversation_id, cx, |c| {
                    assign(&mut c.compaction, Some(notice.compaction))
                });
            }
            t if t == ConversationConfigNotice::TYPE => {
                let Some(notice) = parse::<ConversationConfigNotice>(data) else {
                    return;
                };
                let config = notice.config;
                self.change_conversation(&notice.conversation_id, cx, |c| {
                    let directory = assign(&mut c.working_directory, config.working_directory);
                    let instructions = assign(&mut c.instructions, config.instructions.flatten());
                    directory || instructions
                });
            }
            t if t == AgentConfigurationChangedNotice::TYPE => {
                if let Some(notice) = parse::<AgentConfigurationChangedNotice>(data) {
                    cx.emit(HubEvent::AgentConfigurationChanged(notice));
                }
            }
            t if t == ConversationDefaultsChangedNotice::TYPE => {
                if parse::<ConversationDefaultsChangedNotice>(data).is_some() {
                    cx.emit(HubEvent::ConversationDefaultsChanged);
                }
            }
            t if t == ConversationHeadNotice::TYPE => {
                let Some(notice) = parse::<ConversationHeadNotice>(data) else {
                    return;
                };
                if let Some(conversation) = self.conversation(&notice.conversation_id, cx) {
                    // A head that is not ours means a branch switch: reload.
                    let open = conversation.read(cx);
                    let ours = open.transcript.read(cx).transcript().head();
                    if notice.head_event_id.as_deref() != ours && open.loaded {
                        self.load_conversation(conversation, cx);
                    }
                }
            }
            _ => (),
        }
    }

    /// Re-derives an open conversation's queued prompts and activity row from
    /// its status and queue.
    fn sync_run(&self, conversation_id: &str, cx: &mut Context<Self>) {
        self.change_conversation(conversation_id, cx, |_| false);
    }

    /// Changes an open conversation; `change` returns whether it changed
    /// anything.
    /// The instructions the daemon just stored for a conversation.
    pub fn set_instructions(
        &self,
        conversation_id: &str,
        instructions: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.change_conversation(conversation_id, cx, |c| {
            assign(&mut c.instructions, instructions)
        });
    }

    fn change_conversation(
        &self,
        conversation_id: &str,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Conversation) -> bool,
    ) {
        let status = self.summary(conversation_id, cx).map(|c| c.status);
        if let Some(conversation) = self.conversation(conversation_id, cx) {
            conversation.update(cx, |c, cx| c.change(status, change, cx));
        }
    }

    /// The conversation's state, if it is open.
    pub fn conversation(
        &self,
        conversation_id: &str,
        cx: &gpui::App,
    ) -> Option<Entity<Conversation>> {
        self.conversations
            .iter()
            .find(|t| t.read(cx).id == conversation_id)
            .cloned()
    }

    /// Reloads a conversation's snapshot and history (`Refresh` on its tab).
    pub fn refresh_conversation(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        if let Some(conversation) = self.conversation(conversation_id, cx) {
            self.load_conversation(conversation, cx);
        }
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
                        s.fail("Could not load the projects", e, cx);
                    });
                    return;
                }
            };
            let _ = this.update(cx, |s, cx| {
                let before = s.selected_project(cx).map(str::to_string);
                s.index
                    .update(cx, |index, cx| index.set_projects(projects.clone(), cx));
                let selected = s.selected_project(cx).map(str::to_string);
                if selected != before
                    && let Some(id) = &selected
                {
                    s.update_tabs(cx, |tabs| tabs.select_project(id));
                }
            });
            let results = futures::future::join_all(projects.iter().map(|project| {
                let params = ConversationListParams {
                    project_id: project.id.clone(),
                    parent_conversation_id: None,
                };
                let client = client.clone();
                async move { client.request::<ConversationListOperation>(&params).await }
            }))
            .await;
            let _ = this.update(cx, |s, cx| {
                let mut listed = true;
                for (project, result) in projects.iter().zip(results) {
                    match result {
                        Ok(items) => {
                            s.delivery.update(cx, |d, cx| d.seed(&items.0, cx));
                            s.conversation_list(&project.id, cx)
                                .update(cx, |list, cx| list.set(items.0, cx))
                        }
                        Err(e) => {
                            listed = false;
                            s.fail("Could not load the conversations", e, cx);
                        }
                    }
                }
                // Lists kept from before a reconnect are all replaced now.
                if listed && s.is_connected(cx) {
                    s.delivery.update(cx, |d, cx| d.listed(cx));
                }
                // What was open before a reconnect; restoring loads the rest.
                for conversation in s.conversations.clone() {
                    if conversation.read(cx).is_requested() {
                        s.load_conversation(conversation, cx);
                    }
                }
                s.restore_tabs(cx);
            });
        })
        .detach();
    }

    /// Switches the project: the sidebar, and the centre's tabs, which are
    /// the project's own (each project keeps its tabs and active tab).
    pub fn select_project(&mut self, project_id: String, cx: &mut Context<Self>) {
        self.switch_project(&project_id, cx);
    }

    fn switch_project(&mut self, project_id: &str, cx: &mut Context<Self>) {
        self.index
            .update(cx, |index, cx| index.select(project_id, cx));
        self.update_tabs(cx, |tabs| tabs.select_project(project_id));
        self.show_session(cx);
    }

    /// After the current session changed: tracks its conversations, loads the
    /// one on screen, marks it seen and saves the sessions.
    fn show_session(&mut self, cx: &mut Context<Self>) {
        let project = self.selected_project(cx).unwrap_or_default().to_string();
        for id in self.tabs(cx).conversations_of(&project) {
            self.track_conversation(&id, cx);
        }
        self.load_shown(cx);
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
    }

    /// Saves the tab sessions, once the persisted ones have been restored.
    fn persist_tabs(&self, cx: &mut gpui::App) {
        if self.pending_tabs.is_none() {
            LocalStorage::set_own(cx, TABS_KEY, &self.tabs(cx).snapshot());
            LocalStorage::set_open_drafts(cx, self.tabs(cx).draft_ids());
        }
    }

    /// Brings back the persisted tab sessions, minus projects, conversations
    /// and drafts that no longer exist, and drafts another browser tab has open.
    fn restore_tabs(&mut self, cx: &mut Context<Self>) {
        let Some(saved) = self.pending_tabs.take() else {
            return;
        };
        let drafts = crate::composer::drafts::all(cx);
        let elsewhere = LocalStorage::drafts_open_elsewhere(cx);
        let index = self.index.read(cx);
        let projects: HashSet<String> = index.projects().iter().map(|p| p.id.clone()).collect();
        let conversations: HashSet<(String, String)> = index
            .all_conversations(cx)
            .map(|c| (c.project_id.clone(), c.id.clone()))
            .collect();
        self.update_tabs(cx, |tabs| {
            tabs.restore(
                saved,
                |p| projects.contains(p),
                |p, id| conversations.contains(&(p.to_string(), id.to_string())),
                |id| drafts.contains_key(&format!("draft:{id}")) && !elsewhere.contains(id),
            )
        });
        LocalStorage::set_open_drafts(cx, self.tabs(cx).draft_ids());
        self.show_session(cx);
    }

    /// Selects the project at `directory`, adding it to Nerve first when it
    /// is new.
    pub fn open_folder(&mut self, directory: String, cx: &mut Context<Self>) {
        let key = crate::projects::project_key(&directory);
        let known = self.index.read(cx).at_directory(&directory);
        if let Some(id) = known.map(|p| p.id.clone()) {
            self.select_project(id.clone(), cx);
            cx.emit(HubEvent::FolderOpened(id));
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
                    s.index
                        .update(cx, |index, cx| index.insert_project(project, cx));
                    s.conversation_list(&id, cx);
                    s.select_project(id.clone(), cx);
                    cx.emit(HubEvent::FolderOpened(id));
                }
                Err(e) => {
                    s.fail(format!("Could not open {key}"), e, cx);
                }
            });
        })
        .detach();
    }

    /// Opens a new draft tab in the selected project and activates it. The
    /// newest unopened saved text of the project comes back with it. Does
    /// nothing without a selected project.
    pub fn new_draft(&mut self, profile: Option<String>, cx: &mut Context<Self>) {
        let Some(project_id) = self.selected_project(cx).map(str::to_string) else {
            return;
        };
        let saved = crate::composer::drafts::all(cx);
        let elsewhere = LocalStorage::drafts_open_elsewhere(cx);
        let restored = crate::composer::drafts::restorable(&saved, &project_id, |id| {
            self.tabs(cx).draft(id).is_some() || elsewhere.contains(id)
        });
        let has_text = restored.is_some();
        self.update_tabs(cx, |tabs| tabs.select_project(&project_id));
        self.update_tabs(cx, |tabs| {
            tabs.open_draft(DraftTab {
                id: restored.unwrap_or_else(|| create_id("draft")),
                project_id,
                profile,
                has_text,
            })
        });
        self.persist_tabs(cx);
    }

    /// Records whether the draft's composer holds unsent text.
    pub fn set_draft_has_text(&mut self, id: &str, has_text: bool, cx: &mut Context<Self>) {
        if self
            .tabs(cx)
            .draft(id)
            .is_some_and(|d| d.has_text != has_text)
        {
            self.update_tabs(cx, |tabs| {
                if let Some(draft) = tabs.draft_mut(id) {
                    draft.has_text = has_text;
                }
            });
        }
    }

    /// Activates an open tab and selects its project.
    pub fn activate_tab(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        if !self.update_tabs(cx, |tabs| tabs.activate(key)) {
            return;
        }
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
    }

    /// Closes the active tab, whatever its kind.
    pub fn close_active_tab(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = self.tabs(cx).active().cloned() {
            self.close_tab(&key, cx);
        }
    }

    /// Closes a tab; the neighbour to the right (else left) becomes active.
    /// A draft's text stays saved.
    pub fn close_tab(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        self.pending_close_focus = None;
        if self.is_file_dirty(key, cx) {
            cx.emit(HubEvent::CloseGuard(vec![key.clone()]));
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
        if keys.iter().any(|key| self.is_file_dirty(key, cx)) {
            cx.emit(HubEvent::CloseGuard(keys.to_vec()));
            return;
        }
        self.close_tabs_now(keys, cx);
    }

    /// Closes every tab except `key`; `key` becomes active when the active
    /// tab closes.
    pub fn close_other_tabs(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        let keys = self.tabs(cx).keys_except(key);
        self.close_tabs(&keys, Some(key), cx);
    }

    /// Closes the tabs right of `key`; `key` becomes active when the active
    /// tab closes.
    pub fn close_tabs_right_of(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        let keys = self.tabs(cx).keys_right_of(key);
        self.close_tabs(&keys, Some(key), cx);
    }

    /// Closes the tabs left of `key`; `key` becomes active when the active
    /// tab closes.
    pub fn close_tabs_left_of(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        let keys = self.tabs(cx).keys_left_of(key);
        self.close_tabs(&keys, Some(key), cx);
    }

    /// Closes tabs without asking (the user decided, or they are clean).
    pub fn close_tabs_now(&mut self, keys: &[TabKey], cx: &mut Context<Self>) {
        let focus = self.pending_close_focus.take();
        let active_closed = self
            .tabs(cx)
            .active()
            .is_some_and(|active| keys.contains(active));
        for key in keys {
            self.close_tab_now(key, cx);
        }
        if active_closed
            && let Some(focus) = focus
            && !keys.contains(&focus)
            && self.tabs(cx).position(&focus).is_some()
        {
            self.update_tabs(cx, |tabs| tabs.activate(&focus));
            self.mark_active_seen(cx);
            self.persist_tabs(cx);
        }
    }

    pub fn is_file_dirty(&self, key: &TabKey, cx: &gpui::App) -> bool {
        self.open.read(cx).is_dirty(key)
    }

    /// Records whether a file tab has unsaved changes.
    pub fn set_file_dirty(&mut self, key: &TabKey, dirty: bool, cx: &mut Context<Self>) {
        self.open.update(cx, |open, cx| {
            // Edited text is work to keep.
            if open.set_dirty(key, dirty, cx) && dirty {
                open.update_tabs(|tabs| tabs.keep(key), cx);
            }
        });
    }

    /// File tabs with unsaved changes, in any project.
    pub fn dirty_file_keys(&self, cx: &gpui::App) -> Vec<TabKey> {
        self.open.read(cx).dirty_files().cloned().collect()
    }

    /// Opens a file of the selected project in a tab (at `line`), or
    /// activates its tab.
    pub fn open_file(&mut self, path: &str, line: Option<u32>, cx: &mut Context<Self>) {
        let Some(project) = self.selected_project(cx).map(str::to_string) else {
            return;
        };
        let file = crate::tabs::FileTab::new(project, path, line);
        let key = TabKey::File(file.id());
        self.update_tabs(cx, |tabs| tabs.open_file(file));
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
        cx.emit(HubEvent::FileOpened { key, line });
    }

    /// Opens a file as a preview tab (a single click): it replaces the
    /// previous preview, and an already open file only gets focus and goes
    /// to `line`.
    pub fn open_file_preview(&mut self, path: &str, line: Option<u32>, cx: &mut Context<Self>) {
        let Some(project) = self.selected_project(cx).map(str::to_string) else {
            return;
        };
        let file = crate::tabs::FileTab::new(project, path, line).previewing();
        let key = TabKey::File(file.id());
        self.update_tabs(cx, |tabs| tabs.open_file(file));
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
        cx.emit(HubEvent::FileOpened { key, line });
    }

    /// Turns a preview tab into a normal tab.
    pub fn keep_tab(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        self.update_tabs(cx, |tabs| tabs.keep(key));
    }

    /// Opens a tool call's tab, in the place of the previewed one.
    pub fn open_tool_call(&mut self, call: crate::tabs::ToolCallTab, cx: &mut Context<Self>) {
        self.update_tabs(cx, |tabs| tabs.open_tool_call(call));
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
    }

    /// Opens the graph of an open conversation's branches, at one of the
    /// user's messages if given.
    pub fn open_history(
        &mut self,
        conversation_id: &str,
        message: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.conversation(conversation_id, cx).is_none() {
            return;
        }
        self.change_conversation(conversation_id, cx, |c| {
            c.graph_at = message;
            true
        });
        self.update_tabs(cx, |tabs| tabs.open_history(conversation_id));
        self.persist_tabs(cx);
    }

    /// The conversation whose branches the active tab shows.
    pub fn active_history<'a>(&self, cx: &'a gpui::App) -> Option<&'a str> {
        match self.tabs(cx).active() {
            Some(TabKey::History(id)) => Some(id),
            _ => None,
        }
    }

    /// Opens a conversation at a message, the user's or a reply; `head` is the end
    /// of the branch it is on when that is not the current one.
    pub fn show_message(
        &mut self,
        conversation_id: String,
        message: String,
        head: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.open_conversation(conversation_id.clone(), cx);
        self.change_conversation(&conversation_id, cx, |c| {
            c.reveal = Some(message);
            true
        });
        if let Some(head) = head {
            self.switch_branch(conversation_id, head, cx);
        }
    }

    /// Drops the offer to switch back.
    pub fn forget_switch(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        self.change_conversation(conversation_id, cx, |c| c.switched.take().is_some());
    }

    /// Goes to the end of another branch; the composer offers the way back.
    pub fn switch_branch(&mut self, conversation_id: String, to: String, cx: &mut Context<Self>) {
        if let Some(conversation) = self.conversation(&conversation_id, cx) {
            conversation.update(cx, |c, cx| {
                let from = c.transcript.read(cx).transcript().head();
                c.switched = from.map(|from| crate::conversation::Switched {
                    from: from.to_string(),
                    to: to.clone(),
                });
                cx.notify();
            });
        }
        self.select_head(conversation_id, Some(to), cx);
    }

    /// Stores the view a file tab was switched to.
    pub fn set_file_display(
        &mut self,
        key: &TabKey,
        display: crate::files::kind::DisplayMode,
        cx: &mut Context<Self>,
    ) {
        if self.update_tabs(cx, |tabs| tabs.set_file_display(key, display)) {
            self.persist_tabs(cx);
        }
    }

    fn close_tab_now(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        self.open
            .update(cx, |open, cx| open.set_dirty(key, false, cx));
        match key {
            TabKey::Conversation(id) => self.close_conversation(id, cx),
            TabKey::Draft(id) => {
                if self.update_tabs(cx, |tabs| tabs.close(key)).is_some() {
                    cx.emit(HubEvent::DraftClosed(id.clone()));
                    self.mark_active_seen(cx);
                    self.persist_tabs(cx);
                }
            }
            TabKey::Diagram(_)
            | TabKey::LaunchOutput(_)
            | TabKey::Command(_)
            | TabKey::GitDiff(_)
            | TabKey::File(_)
            | TabKey::Compare(_)
            | TabKey::PullRequest(_)
            | TabKey::Issue(_)
            | TabKey::RequestPreview(_)
            | TabKey::ToolCall(_)
            | TabKey::History(_)
            | TabKey::Settings(_) => {
                if self.update_tabs(cx, |tabs| tabs.close(key)).is_some() {
                    self.mark_active_seen(cx);
                    self.persist_tabs(cx);
                }
            }
        }
    }

    /// Opens (or refreshes) a next-request preview tab of its project and
    /// activates it.
    pub fn open_request_preview(&mut self, preview: RequestPreviewTab, cx: &mut Context<Self>) {
        let project_id = preview.project_id.clone();
        if self.selected_project(cx) != Some(project_id.as_str())
            && self.project(&project_id, cx).is_some()
        {
            self.switch_project(&project_id, cx);
        }
        self.update_tabs(cx, |tabs| tabs.open_request_preview(preview));
    }

    /// Switches a request preview between its system prompt and tools;
    /// `false` when nothing changed.
    pub fn set_request_preview_section(
        &mut self,
        id: &str,
        section: PreviewSection,
        cx: &mut Context<Self>,
    ) -> bool {
        self.update_tabs(cx, |tabs| tabs.set_request_preview_section(id, section))
    }

    /// Opens or focuses the settings tab at `target`.
    pub fn open_settings(&mut self, target: SettingsTarget, cx: &mut Context<Self>) {
        // A link into another project selects it: a tab never changes its
        // project.
        if let Some(project) = &target.project_id
            && self.index.read(cx).project(project).is_some()
            && self.selected_project(cx) != Some(project)
        {
            self.select_project(project.clone(), cx);
        }
        // An empty page (the gear) leaves the tab where it is.
        let location = (!target.page.is_empty()).then(|| {
            let location = crate::settings::pages::resolve(&target);
            (location.page.to_string(), location.item, location.section)
        });
        self.update_tabs(cx, |tabs| tabs.open_settings(location));
        self.persist_tabs(cx);
    }

    /// Records the page a Settings tab shows.
    pub fn set_settings_location(
        &mut self,
        id: &str,
        page: &str,
        item: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.update_tabs(cx, |tabs| tabs.set_settings_location(id, page, item));
        self.persist_tabs(cx);
    }

    /// Opens the review dialog: the one place an item is trusted.
    pub fn open_review(
        &mut self,
        targets: Vec<ConfigurationReviewTarget>,
        start: usize,
        cx: &mut Context<Self>,
    ) {
        if !targets.is_empty() {
            cx.emit(HubEvent::OpenReview { targets, start });
        }
    }

    /// Opens a Mermaid diagram in a tab of the current project, or activates
    /// its tab if already open.
    pub fn open_diagram(&mut self, source: &str, cx: &mut Context<Self>) {
        let title = crate::mermaid::title(source);
        self.update_tabs(cx, |tabs| {
            tabs.open_diagram(crate::tabs::DiagramTab::new(title, source.to_string()))
        });
        self.persist_tabs(cx);
    }

    /// Whether something else is shown in place of the active tab.
    pub fn set_tab_covered(&mut self, covered: bool, cx: &mut Context<Self>) {
        if self.tab_covered != covered {
            self.tab_covered = covered;
            self.mark_active_seen(cx);
        }
    }

    /// Also when the user returns to the window.
    pub fn mark_active_seen(&self, cx: &mut Context<Self>) {
        if self.tab_covered {
            return;
        }
        if let Some(id) = self.tabs(cx).active_conversation().map(str::to_string) {
            self.mark_seen(&id, cx);
        }
    }

    /// The conversation's indicator, with an unseen result shown as
    /// [`Indicator::ResultReady`].
    pub fn indicator(
        &self,
        summary: &ConversationSummary,
        cx: &gpui::App,
    ) -> crate::activity::Indicator {
        let unseen = self
            .index
            .read(cx)
            .list(&summary.project_id)
            .is_some_and(|list| list.read(cx).unseen().contains(&summary.id));
        crate::activity::Indicator::of(summary).with_unseen(unseen)
    }

    /// Opens a conversation in a tab, or activates its tab if already open.
    pub fn open_conversation(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        if let Some(project_id) = self
            .summary(&conversation_id, cx)
            .map(|s| s.project_id.clone())
            .filter(|p| self.selected_project(cx) != Some(p.as_str()))
        {
            self.switch_project(&project_id, cx);
        }
        self.mark_seen(&conversation_id, cx);
        self.update_tabs(cx, |tabs| tabs.open_conversation(&conversation_id));
        self.ensure_conversation(&conversation_id, cx);
        self.persist_tabs(cx);
    }

    /// The conversation on screen: the sub-agent the active tab shows, else
    /// the tab's own.
    pub fn viewed_conversation<'a>(&self, cx: &'a gpui::App) -> Option<&'a str> {
        self.open.read(cx).viewed_conversation()
    }

    /// The tab's lead while one of its sub-agents is on screen.
    pub fn viewing_agent<'a>(&self, cx: &'a gpui::App) -> Option<&'a str> {
        self.open.read(cx).viewing_agent()
    }

    fn show_lead(&self, lead: &str, cx: &mut Context<Self>) -> Option<String> {
        self.open.update(cx, |open, cx| open.show_lead(lead, cx))
    }

    /// The conversation `id` was spawned by.
    fn parent_of(&self, id: &str, cx: &gpui::App) -> Option<String> {
        self.summary(id, cx)?.parent_conversation_id.clone()
    }

    /// Whether the conversation is a sub-agent, which takes prompts only
    /// from its lead.
    pub fn is_sub_agent(&self, id: &str, cx: &gpui::App) -> bool {
        self.parent_of(id, cx).is_some()
    }

    /// Opens a sub-agent in the tab of its lead (the web's `viewAgent`),
    /// opening that tab if needed. A sub-agent that is itself an open tab
    /// activates that tab. The lead's own id returns to the lead.
    pub fn open_agent(&mut self, id: String, cx: &mut Context<Self>) {
        let lead = crate::agent_view::root_of(&id, |c| self.parent_of(c, cx));
        self.open_in_lead(id, lead, cx);
    }

    /// Opens what a system notification is about. Its conversation `root` is
    /// known even while the sub-agent `target` is not loaded.
    pub fn open_notification(&mut self, root: String, target: String, cx: &mut Context<Self>) {
        // Deleted since it was posted.
        if self.summary(&root, cx).is_none() {
            return;
        }
        self.open_in_lead(target, root, cx);
    }

    fn open_in_lead(&mut self, id: String, lead: String, cx: &mut Context<Self>) {
        let tab_open = self
            .tabs(cx)
            .items()
            .iter()
            .any(|t| matches!(t, crate::tabs::Tab::Conversation(c) if *c == id));
        if tab_open || lead == id {
            self.open_conversation(id.clone(), cx);
            // Opening a lead (Back in the agents list) shows its own transcript.
            if let Some(agent) = self.show_lead(&id, cx) {
                self.drop_agent(&agent, cx);
            }
            return;
        }
        self.open_conversation(lead.clone(), cx);
        let previous = self
            .open
            .update(cx, |open, cx| open.show_agent(&lead, &id, cx));
        if let Some(previous) = previous {
            self.drop_agent(&previous, cx);
        }
        self.ensure_conversation(&id, cx);
    }

    /// Returns the active tab to its lead conversation.
    pub fn leave_agent(&mut self, cx: &mut Context<Self>) {
        let Some(lead) = self.active_conversation(cx).map(str::to_string) else {
            return;
        };
        if let Some(agent) = self.show_lead(&lead, cx) {
            self.drop_agent(&agent, cx);
        }
    }

    /// Releases a sub-agent's conversation once no tab shows or holds it.
    fn drop_agent(&mut self, agent: &str, cx: &mut Context<Self>) {
        let held = self.open.read(cx).is_viewed(agent)
            || self
                .tabs(cx)
                .items()
                .iter()
                .any(|t| matches!(t, crate::tabs::Tab::Conversation(c) if c == agent));
        if !held {
            self.conversations.retain(|t| t.read(cx).id != agent);
            self.subscribe(cx);
        }
    }

    /// Loads what the active tab shows, unless that has started. The other
    /// tabs load when they are shown: a long conversation is megabytes, and
    /// loading them together delays the one on screen.
    fn load_shown(&mut self, cx: &mut Context<Self>) {
        let shown: Vec<String> = {
            let open = self.open.read(cx);
            let command = open.tabs().active_command();
            [
                open.viewed_conversation(),
                open.viewing_agent(),
                self.active_history(cx),
                command.map(|command| command.conversation_id.as_str()),
            ]
            .into_iter()
            .flatten()
            .map(str::to_string)
            .collect()
        };
        for id in shown {
            if let Some(conversation) = self.conversation(&id, cx)
                && !conversation.read(cx).is_requested()
            {
                self.load_conversation(conversation, cx);
            }
        }
    }

    /// The open conversation's state, added without loading it.
    fn track_conversation(
        &mut self,
        conversation_id: &str,
        cx: &mut Context<Self>,
    ) -> Entity<Conversation> {
        self.conversation(conversation_id, cx).unwrap_or_else(|| {
            let conversation = cx.new(|cx| Conversation::new(conversation_id.to_string(), cx));
            self.conversations.push(conversation.clone());
            conversation
        })
    }

    fn ensure_conversation(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        let conversation = self.track_conversation(conversation_id, cx);
        if !conversation.read(cx).is_requested() {
            self.load_conversation(conversation, cx);
        }
    }

    /// The draft's first message created `conversation_id`: it takes the
    /// draft's place in the strip, and the draft's saved text.
    fn promote_draft(&mut self, draft_id: &str, conversation_id: &str, cx: &mut Context<Self>) {
        let Some(draft) = self.tabs(cx).draft(draft_id).cloned() else {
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
        self.update_tabs(cx, |tabs| tabs.promote(draft_id, conversation_id));
        self.persist_tabs(cx);
        self.ensure_conversation(conversation_id, cx);
        self.mark_seen(conversation_id, cx);
        cx.emit(HubEvent::DraftClosed(draft_id.to_string()));
    }

    /// Closes a conversation tab; the neighbour to the right (else left)
    /// becomes active.
    pub fn close_conversation(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        self.update_tabs(cx, |tabs| {
            tabs.close_conversation_everywhere(conversation_id)
        });
        if let Some(agent) = self.show_lead(conversation_id, cx) {
            self.drop_agent(&agent, cx);
        }
        self.conversations
            .retain(|t| t.read(cx).id != conversation_id);
        self.send_state
            .update(cx, |s, cx| s.clear_error(conversation_id, cx));
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
        self.subscribe(cx);
    }

    /// Opens a pull request in a centre tab of the current project, or
    /// activates its tab.
    pub fn open_pull_request(&mut self, repo: &str, number: u64, cx: &mut Context<Self>) {
        self.update_tabs(cx, |tabs| {
            tabs.open_pull_request(crate::tabs::PullRequestTab {
                repo: repo.to_string(),
                number,
            })
        });
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
    }

    /// As [`Self::open_pull_request`], for an issue.
    pub fn open_issue(&mut self, repo: &str, number: u64, cx: &mut Context<Self>) {
        self.update_tabs(cx, |tabs| {
            tabs.open_issue(crate::tabs::IssueTab {
                repo: repo.to_string(),
                number,
            })
        });
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
    }

    /// Opens a file's diff in a centre tab of the current project, or
    /// activates its tab.
    pub fn open_git_diff(&mut self, diff: crate::git_diff::GitDiffTab, cx: &mut Context<Self>) {
        self.update_tabs(cx, |tabs| tabs.open_git_diff(diff));
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
    }

    /// Opens the disk-against-draft comparison of an open file tab in a
    /// centre tab, or activates it.
    pub fn open_compare(&mut self, compare: crate::tabs::CompareTab, cx: &mut Context<Self>) {
        self.update_tabs(cx, |tabs| tabs.open_compare(compare));
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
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
                None => tracing::debug!("launch.get: no such launch"),
            });
        })
        .detach();
    }

    /// Opens a background command's output tab, activating it, or falls back
    /// to a launch of the same id (`openTaskFromNotice` on the web).
    pub fn open_task(&mut self, id: &str, cx: &mut Context<Self>) {
        let bash = self.commands.read(cx).get(id).cloned().or_else(|| {
            self.conversations.iter().find_map(|conversation| {
                conversation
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
        self.commands
            .update(cx, |c, cx| c.merge(std::slice::from_ref(bash), cx));
        if let Some(project_id) = self.index.read(cx).project_of(&bash.conversation_id, cx)
            && self.selected_project(cx) != Some(project_id.as_str())
        {
            self.switch_project(&project_id, cx);
        }
        self.update_tabs(cx, |tabs| {
            tabs.open_command(CommandTab {
                id: bash.id.clone(),
                conversation_id: bash.conversation_id.clone(),
                command: bash.command.clone(),
            })
        });
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
    }

    /// [`Hub::open_launch_output`] for a run already at hand.
    pub fn open_launch_run(
        &mut self,
        run: &crate::launches::types::LaunchRecord,
        cx: &mut Context<Self>,
    ) {
        if let Some(project_id) = run
            .project_id
            .clone()
            .filter(|p| self.selected_project(cx) != Some(p.as_str()))
            .filter(|p| self.project(p, cx).is_some())
        {
            self.switch_project(&project_id, cx);
        }
        let entry = crate::launch_output::entry::entry_id(run);
        let selected =
            crate::launch_output::entry::selection(self.launches.read(cx).launches(), run);
        self.update_tabs(cx, |tabs| tabs.open_launch_output(&entry, selected));
        self.launches
            .update(cx, |m, cx| m.set_active_launch(Some(run.id.clone()), cx));
        self.mark_active_seen(cx);
        self.persist_tabs(cx);
    }

    /// Makes the launch tab of `run`'s entry show that run. The newest run
    /// is followed: the tab moves on when the launch starts again.
    pub fn show_launch_run(
        &mut self,
        run: &crate::launches::types::LaunchRecord,
        cx: &mut Context<Self>,
    ) {
        let entry = crate::launch_output::entry::entry_id(run);
        let selected =
            crate::launch_output::entry::selection(self.launches.read(cx).launches(), run);
        self.update_tabs(cx, |tabs| tabs.show_launch_run(&entry, selected.as_deref()));
        self.launches
            .update(cx, |m, cx| m.set_active_launch(Some(run.id.clone()), cx));
    }

    /// Moves a tab to `to` (an index in the current order).
    pub fn move_tab(&mut self, key: &TabKey, to: usize, cx: &mut Context<Self>) {
        self.update_tabs(cx, |tabs| tabs.move_tab(key, to));
        self.persist_tabs(cx);
    }

    /// Moves a tab one slot left (`delta` −1) or right (+1).
    pub fn shift_tab(&mut self, key: &TabKey, delta: isize, cx: &mut Context<Self>) {
        if self.update_tabs(cx, |tabs| tabs.shift_tab(key, delta)) {
            self.persist_tabs(cx);
        }
    }

    /// Fetches snapshot and full history, then subscribes from the snapshot's sequence.
    fn load_conversation(&mut self, conversation: Entity<Conversation>, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let id = conversation.read(cx).id.clone();
        let generation = conversation.update(cx, |c, _| c.start_load());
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
                    let first = history.is_empty();
                    let page = client
                        .request::<ConversationGetHistory>(&ConversationGetHistoryParams {
                            conversation_id: id.clone(),
                            before_event_id: before,
                            limit: if first { FIRST_PAGE } else { HISTORY_PAGE },
                        })
                        .await?
                        .0;
                    before = older_than(&page);
                    history.extend(page);
                    if before.is_none() {
                        break;
                    }
                    if first {
                        timing.first_page_fetched();
                        let _ = this.update(cx, |hub, cx| {
                            let status = hub.summary(&id, cx).map(|c| c.status);
                            conversation.update(cx, |c, cx| {
                                c.preview(generation, &snapshot, &history, status, cx)
                            });
                        });
                    }
                }
                timing.history_fetched(history.len());
                Ok::<_, nerve_client::ClientError>((snapshot, history))
            }
            .await;
            let _ = this.update(cx, |hub, cx| {
                let status = hub.summary(&id, cx).map(|c| c.status);
                let loaded = match loaded {
                    Ok(loaded) => loaded,
                    Err(e) => {
                        return conversation
                            .update(cx, |c, cx| c.load_failed(generation, e.to_string(), cx));
                    }
                };
                let async_bash = loaded.0.async_bash.clone();
                let applied =
                    conversation.update(cx, |c, cx| c.load(generation, loaded, timing, status, cx));
                if applied {
                    hub.commands
                        .update(cx, |c, cx| c.replace(&id, &async_bash, cx));
                    hub.subscribe(cx);
                    hub.sync_children(&conversation, cx);
                }
            });
        })
        .detach();
    }

    /// Brings open sub-agents up to date with the summaries their lead's
    /// load brought: a sub-agent can finish loading first.
    fn sync_children(&self, lead: &Entity<Conversation>, cx: &mut Context<Self>) {
        let children: Vec<String> = lead
            .read(cx)
            .children
            .iter()
            .map(|child| child.id.clone())
            .collect();
        for id in children {
            self.sync_run(&id, cx);
        }
    }

    /// The server's subscription model is a full set: every open conversation.
    fn subscribe(&self, cx: &gpui::App) {
        let cursors = self
            .conversations
            .iter()
            .map(|c| c.read(cx))
            .filter(|c| c.loaded)
            .map(|c| StreamCursor {
                stream: conversation_stream(&c.id),
                processed_seq: c.transcript.read(cx).processed_seq,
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
        if text.is_empty() || self.send_state.read(cx).sending() || !self.is_connected(cx) {
            return false;
        }
        let (existing, draft) = match self.tabs(cx).active() {
            Some(TabKey::Conversation(id)) => (Some(id.clone()), None),
            Some(TabKey::Draft(id)) => (None, self.tabs(cx).draft(id).cloned()),
            Some(
                TabKey::Diagram(_)
                | TabKey::LaunchOutput(_)
                | TabKey::Command(_)
                | TabKey::GitDiff(_)
                | TabKey::File(_)
                | TabKey::Compare(_)
                | TabKey::PullRequest(_)
                | TabKey::Issue(_)
                | TabKey::RequestPreview(_)
                | TabKey::ToolCall(_)
                | TabKey::History(_)
                | TabKey::Settings(_),
            )
            | None => return false,
        };
        let Some(source) = existing
            .clone()
            .or_else(|| draft.as_ref().map(|d| d.id.clone()))
        else {
            return false;
        };
        self.send_state
            .update(cx, |s, cx| s.start_sending(&source, cx));
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            // Where a failure shows: the draft until its conversation exists.
            let mut shown_in = source;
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
                            .read_with(cx, |s, cx| {
                                s.project(&project_id, cx).map(|p| p.directory.clone())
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
                        shown_in = id.clone();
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
                s.send_state.update(cx, |s, cx| s.finish_sending(cx));
                match result {
                    Ok(conversation_id) if from_draft => {
                        cx.emit(HubEvent::DraftSent { conversation_id })
                    }
                    Ok(_) => {}
                    Err(e) => s.fail_in(&shown_in, "Could not send the message", e, cx),
                }
            });
        })
        .detach();
        true
    }

    /// Runs a conversation's `request` in the background and shows its error,
    /// if any, with that conversation.
    fn run(
        &mut self,
        conversation_id: &str,
        what: &'static str,
        request: impl std::future::Future<Output = Result<(), nerve_client::ClientError>> + 'static,
        cx: &mut Context<Self>,
    ) {
        let conversation_id = conversation_id.to_string();
        cx.spawn(async move |this, cx| {
            if let Err(e) = request.await {
                let _ = this.update(cx, |s, cx| {
                    s.fail_in(&conversation_id, what, e, cx);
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
        let id = conversation_id.clone();
        self.run(
            &id,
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
        let id = conversation_id.clone();
        self.run(
            &id,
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
                    s.fail("Could not remove the project", e, cx);
                }
            });
        })
        .detach();
    }

    /// Applies a removed project to the hub: its conversations, tabs and
    /// drafts go, and the selection moves when it was the current project.
    fn project_removed(&mut self, project_id: &str, cx: &mut Context<Self>) {
        let was_selected = self.selected_project(cx) == Some(project_id);
        let mut ids = self.tabs(cx).conversations_of(project_id);
        ids.extend(
            self.index
                .update(cx, |index, cx| index.remove_project(project_id, cx)),
        );
        for id in ids {
            self.close_conversation(&id, cx);
        }
        self.update_tabs(cx, |tabs| tabs.remove_project(project_id));
        let index = self.index.clone();
        self.commands.update(cx, |commands, cx| {
            let live: HashSet<String> = index
                .read(cx)
                .all_conversations(cx)
                .map(|c| c.id.clone())
                .collect();
            commands.retain(|c| live.contains(&c.conversation_id), cx);
        });
        if was_selected {
            match self.selected_project(cx).map(str::to_string) {
                Some(id) => self.switch_project(&id, cx),
                None => self.show_session(cx),
            }
        } else {
            self.persist_tabs(cx);
        }
    }

    /// Deletes `ids` one by one (the Clean up dialog), skipping any that are
    /// busy by the time their turn comes.
    pub fn delete_conversations(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            for conversation_id in ids {
                let busy = this
                    .update(cx, |s, cx| {
                        s.summary(&conversation_id, cx).is_some_and(|c| {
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
                        s.fail("Could not clean up conversations", e, cx);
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
        let id = conversation_id.clone();
        self.run(
            &id,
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
    pub fn cancel_input(
        &mut self,
        conversation_id: &str,
        input_id: String,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        self.run(
            conversation_id,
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
        let conversation = self.conversation(conversation_id, cx)?;
        let text = conversation
            .read(cx)
            .queue
            .iter()
            .find(|q| q.input_id == input_id)
            .and_then(|q| match &q.content {
                nerve_client::contracts::QueuedInputContent::Variant0(text) => Some(text.clone()),
                _ => None,
            })?;
        self.cancel_input(conversation_id, input_id.to_string(), cx);
        Some(text)
    }

    /// Summarises the conversation to free context: at once, or while the
    /// agent runs, after its current step.
    pub fn compact(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let id = conversation_id.clone();
        self.run(
            &id,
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
        let id = conversation_id.clone();
        self.run(
            &id,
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
        let id = conversation_id.clone();
        self.run(
            &id,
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

    /// Cancels a scheduled compaction; one that runs goes on.
    pub fn cancel_compaction(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let id = conversation_id.clone();
        self.run(
            &id,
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
    pub fn cancel_async_bash(
        &mut self,
        conversation_id: &str,
        bash_id: String,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        self.run(
            conversation_id,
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
        let Some(conversation_id) = self.viewed_conversation(cx).map(str::to_string) else {
            return;
        };
        self.stop_conversation(conversation_id, cx);
    }

    /// Stops a conversation's run and its background work: the one on screen,
    /// or a sub-agent.
    pub fn stop_conversation(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        // The activity row says "Stopping…" until the status leaves running.
        self.change_conversation(&conversation_id, cx, |c| assign(&mut c.stopping, true));
        self.delivery
            .update(cx, |d, cx| d.note_stop(&conversation_id, cx));
        let stopped = conversation_id.clone();
        cx.spawn(async move |this, cx| {
            if let Err(e) = client
                .request::<ConversationStop>(&ConversationStopParams { conversation_id })
                .await
            {
                let _ = this.update(cx, |s, cx| {
                    s.fail_in(&stopped, "Could not stop", e, cx);
                    s.delivery.update(cx, |d, _| d.stop_failed(&stopped));
                    s.change_conversation(&stopped, cx, |c| assign(&mut c.stopping, false));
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
        let id = conversation_id.clone();
        self.run(
            &id,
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
        if text.is_empty() || self.send_state.read(cx).sending() || !self.is_connected(cx) {
            return false;
        }
        self.send_state
            .update(cx, |s, cx| s.start_sending(&conversation_id, cx));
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
                s.send_state.update(cx, |s, cx| s.finish_sending(cx));
                if let Err(e) = result {
                    s.fail_in(&conversation_id, "Could not send the edited message", e, cx);
                }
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
        let started = self
            .send_state
            .update(cx, |s, cx| s.start_fork(&conversation_id, cx));
        if !started {
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .request::<ConversationFork>(&ConversationForkParams {
                    conversation_id: conversation_id.clone(),
                    event_id,
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.send_state
                    .update(cx, |s, cx| s.finish_fork(&conversation_id, cx));
                match result {
                    Ok(snapshot) => {
                        let id = snapshot.conversation.id.clone();
                        let title = snapshot.conversation.title.clone();
                        let source = Some(conversation_id.as_str());
                        if s.active_conversation(cx) == source || s.active_history(cx) == source {
                            s.open_conversation(id, cx);
                        } else {
                            s.send_state
                                .update(cx, |s, cx| s.offer_forked(id, title, cx));
                        }
                    }
                    Err(e) => s.fail_in(&conversation_id, "Could not fork", e, cx),
                }
                // The new conversation's summary arrives with its
                // `conversation.changed` notice.
            });
        })
        .detach();
    }

    /// Opens the fork the status bar offers.
    pub fn open_forked(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.send_state.update(cx, |s, cx| s.take_forked(cx)) {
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
        if self.send_state.read(cx).is_forking(conversation_id)
            || self
                .summary(conversation_id, cx)
                .is_some_and(|c| active(c.status))
        {
            return true;
        }
        self.conversation(conversation_id, cx)
            .is_some_and(|c| c.read(cx).has_stoppable_work())
    }

    /// Whether the open conversation is running (or waiting on a tool/sub-agent).
    pub fn is_busy(&self, cx: &gpui::App) -> bool {
        self.viewed_conversation(cx)
            .map(str::to_string)
            .and_then(|id| self.summary(&id, cx))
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
        let Some(conversation) = self
            .viewed_conversation(cx)
            .and_then(|id| self.conversation(id, cx))
        else {
            return false;
        };
        conversation.read(cx).has_stoppable_work()
    }
}

#[cfg(test)]
#[path = "tests/hub.rs"]
mod tests;
