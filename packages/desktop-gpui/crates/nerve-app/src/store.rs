//! App state: connection, projects, conversation lists, the open threads (one
//! per centre tab) and routing of live events. Views observe [`Store`] and
//! [`Thread`].

use std::collections::{HashMap, VecDeque};
use std::num::NonZeroU64;

use futures::StreamExt;
use futures::channel::oneshot;
use gpui::{AppContext, Context, Entity, Task};
use nerve_client::contracts::operations::{
    ConversationCreate, ConversationGetHistory, ConversationGetSnapshot, ConversationList,
    ConversationStop, InputSubmit, ProjectList,
};
use nerve_client::contracts::{
    ConversationChangedNotice, ConversationCreateParams, ConversationCreateParamsConfig,
    ConversationDeletedNotice, ConversationEvent, ConversationGetHistoryParams,
    ConversationGetSnapshotParams, ConversationHeadNotice, ConversationListParams,
    ConversationLiveNotice, ConversationStopParams, ConversationSummary, ConversationSummaryStatus,
    ConversationToolCallNotice, ConversationToolCallNoticeToolCall, InputSubmitParams,
    InputSubmitParamsSource, Notice, Project, ProjectListParams,
};
use nerve_client::{
    Client, ClientEvent, DaemonTarget, StreamCursor, StreamEvent, conversation_stream, create_id,
};

use crate::transcript::Transcript;

#[derive(Clone, Debug, PartialEq)]
pub enum Connection {
    Connecting,
    Connected,
    Disconnected(String),
}

pub struct Store {
    client: Client,
    pub connection: Connection,
    pub projects: Vec<Project>,
    /// Top-level conversations per project, in display order.
    pub conversations: HashMap<String, Vec<ConversationSummary>>,
    pub selected_project: Option<String>,
    /// Open conversations, in tab order.
    pub threads: Vec<Entity<Thread>>,
    /// The active tab; `None` is the new-conversation draft.
    pub active: Option<String>,
    pub sending: bool,
    pub error: Option<String>,
    /// Recent client events, newest last, for the Logs panel.
    pub log: VecDeque<LogLine>,
    /// Set when the daemon this app started has exited.
    pub daemon_exit: Option<String>,
    _events: Task<()>,
    _daemon: Option<Task<()>>,
}

#[derive(Clone, Debug)]
pub struct LogLine {
    pub time: String,
    pub kind: &'static str,
    pub text: String,
}

const LOG_LIMIT: usize = 500;

impl Store {
    /// `daemon_exit` resolves when the daemon this app started exits.
    pub fn new(
        target: DaemonTarget,
        daemon_exit: Option<oneshot::Receiver<String>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let (client, mut events) = Client::connect(target);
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
        Self {
            client,
            connection: Connection::Connecting,
            projects: Vec::new(),
            conversations: HashMap::new(),
            selected_project: None,
            threads: Vec::new(),
            active: None,
            sending: false,
            error: None,
            log: VecDeque::new(),
            daemon_exit: None,
            _events: pump,
            _daemon: daemon_exit.map(|exit| {
                cx.spawn(async move |this, cx| {
                    let Ok(text) = exit.await else { return };
                    let _ = this.update(cx, |store, cx| {
                        store.push_log("daemon", text.clone());
                        store.daemon_exit = Some(text);
                        cx.notify();
                    });
                })
            }),
        }
    }

    pub fn selected_conversation(&self, _cx: &gpui::App) -> Option<String> {
        self.active.clone()
    }

    pub fn active_thread(&self, cx: &gpui::App) -> Option<Entity<Thread>> {
        let id = self.active.as_deref()?;
        self.thread_for(id, cx)
    }

    fn push_log(&mut self, kind: &'static str, text: impl Into<String>) {
        if self.log.len() == LOG_LIMIT {
            self.log.pop_front();
        }
        self.log.push_back(LogLine {
            time: chrono::Local::now().format("%H:%M:%S").to_string(),
            kind,
            text: text.into(),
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
        match event {
            ClientEvent::Connecting => {
                self.connection = Connection::Connecting;
                self.push_log("client", "connecting");
            }
            ClientEvent::Connected { .. } => {
                self.connection = Connection::Connected;
                self.push_log("client", "connected");
                self.reload(cx);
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
                self.handle_notice(&event_type, data, cx)
            }
            ClientEvent::StreamEvents { stream, events } => {
                self.push_log("stream", format!("{stream} +{}", events.len()));
                let thread = self
                    .threads
                    .iter()
                    .find(|t| conversation_stream(&t.read(cx).id) == stream)
                    .cloned();
                if let Some(thread) = thread {
                    let gap = thread.update(cx, |t, cx| t.apply_stream(&stream, events, cx));
                    if gap {
                        self.load_thread(thread, cx);
                    }
                }
            }
            ClientEvent::SubscriptionUpdated(_) => {}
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
                if notice.summary.parent_conversation_id.is_some() {
                    return;
                }
                let list = self.conversations.entry(notice.project_id).or_default();
                list.retain(|c| c.id != notice.summary.id);
                list.push(notice.summary);
                sort_conversations(list);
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
                        cx.notify();
                    });
                }
            }
            t if t == ConversationToolCallNotice::TYPE => {
                let Some(notice) = parse::<ConversationToolCallNotice>(data) else {
                    return;
                };
                if let Some(thread) = self.thread_for(&notice.conversation_id, cx) {
                    thread.update(cx, |t, cx| {
                        match notice.tool_call {
                            ConversationToolCallNoticeToolCall::ToolCall(call) => t
                                .transcript
                                .set_tool_state(call.id, call.provider_call_id, call.state),
                            ConversationToolCallNoticeToolCall::Object { id, .. } => {
                                t.transcript.remove_tool_state(&id)
                            }
                        }
                        cx.notify();
                    });
                }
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
            _ => {}
        }
        cx.notify();
    }

    fn thread_for(&self, conversation_id: &str, cx: &gpui::App) -> Option<Entity<Thread>> {
        self.threads
            .iter()
            .find(|t| t.read(cx).id == conversation_id)
            .cloned()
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
                if s.selected_project.is_none() {
                    s.selected_project = projects.first().map(|p| p.id.clone());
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
                for thread in s.threads.clone() {
                    s.load_thread(thread, cx);
                }
            });
        })
        .detach();
    }

    /// Switches the project shown in the sidebar and starts a draft there.
    /// Open tabs stay open.
    pub fn select_project(&mut self, project_id: String, cx: &mut Context<Self>) {
        self.selected_project = Some(project_id);
        self.active = None;
        cx.notify();
    }

    /// Activates the new-conversation draft in the selected project.
    pub fn new_draft(&mut self, cx: &mut Context<Self>) {
        self.active = None;
        cx.notify();
    }

    /// Opens a conversation in a tab, or activates its tab if already open.
    pub fn open_conversation(&mut self, conversation_id: String, cx: &mut Context<Self>) {
        if let Some(summary) = self.summary(&conversation_id) {
            self.selected_project = Some(summary.project_id.clone());
        }
        self.active = Some(conversation_id.clone());
        if self.thread_for(&conversation_id, cx).is_none() {
            let thread = cx.new(|_| Thread::new(conversation_id));
            self.threads.push(thread.clone());
            self.load_thread(thread, cx);
        }
        cx.notify();
    }

    /// Closes a tab; the neighbour to the right (else left) becomes active.
    pub fn close_conversation(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        let Some(ix) = self
            .threads
            .iter()
            .position(|t| t.read(cx).id == conversation_id)
        else {
            return;
        };
        self.threads.remove(ix);
        if self.active.as_deref() == Some(conversation_id) {
            self.active = self
                .threads
                .get(ix)
                .or_else(|| ix.checked_sub(1).and_then(|i| self.threads.get(i)))
                .map(|t| t.read(cx).id.clone());
        }
        self.subscribe(cx);
        cx.notify();
    }

    /// Moves a tab to `to` (an index in the current order).
    pub fn move_tab(&mut self, conversation_id: &str, to: usize, cx: &mut Context<Self>) {
        let Some(from) = self
            .threads
            .iter()
            .position(|t| t.read(cx).id == conversation_id)
        else {
            return;
        };
        let thread = self.threads.remove(from);
        let to = if from < to { to - 1 } else { to };
        self.threads.insert(to.min(self.threads.len()), thread);
        cx.notify();
    }

    /// Fetches snapshot and full history, then subscribes from the snapshot's sequence.
    fn load_thread(&mut self, thread: Entity<Thread>, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let id = thread.read(cx).id.clone();
        let generation = thread.update(cx, |t, _| {
            t.generation += 1;
            t.generation
        });
        cx.spawn(async move |this, cx| {
            let loaded = async {
                let snapshot = client
                    .request::<ConversationGetSnapshot>(&ConversationGetSnapshotParams {
                        conversation_id: id.clone(),
                    })
                    .await?;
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
                Ok::<_, nerve_client::ClientError>((snapshot, history))
            }
            .await;
            let _ = this.update(cx, |store, cx| {
                let mut subscribe = false;
                thread.update(cx, |t, cx| {
                    if t.generation != generation {
                        return;
                    }
                    match loaded {
                        Ok((snapshot, history)) => {
                            let mut transcript = Transcript::new(
                                history,
                                snapshot.conversation.head_event_id.clone(),
                            );
                            for call in snapshot.tool_calls {
                                transcript.set_tool_state(
                                    call.id,
                                    call.provider_call_id,
                                    call.state,
                                );
                            }
                            t.transcript = transcript;
                            t.processed_seq = snapshot.last_sequence;
                            t.loaded = true;
                            t.error = None;
                            subscribe = true;
                        }
                        Err(e) => t.error = Some(e.to_string()),
                    }
                    cx.notify();
                });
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

    /// Sends a prompt to the open conversation, or starts one in the selected project.
    pub fn submit(&mut self, text: String, cx: &mut Context<Self>) -> bool {
        let text = text.trim().to_string();
        if text.is_empty() || self.sending || self.connection != Connection::Connected {
            return false;
        }
        let existing = self.selected_conversation(cx);
        let Some(project_id) = self.selected_project.clone() else {
            return false;
        };
        self.sending = true;
        self.error = None;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = async {
                let conversation_id = match existing {
                    Some(id) => id,
                    None => {
                        let id = create_id("conv");
                        client
                            .request::<ConversationCreate>(&ConversationCreateParams {
                                id: id.clone(),
                                project_id,
                                title: "New Conversation".into(),
                                config: ConversationCreateParamsConfig {
                                    instructions: None,
                                    system_prompt: None,
                                    working_directory: None,
                                },
                                overrides: None,
                                agent_profile: None,
                                parent_conversation_id: None,
                            })
                            .await?;
                        let _ = this.update(cx, |s, cx| s.open_conversation(id.clone(), cx));
                        id
                    }
                };
                client
                    .request::<InputSubmit>(&InputSubmitParams {
                        conversation_id,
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
                    s.error = Some(e.to_string());
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(conversation_id) = self.selected_conversation(cx) else {
            return;
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            if let Err(e) = client
                .request::<ConversationStop>(&ConversationStopParams { conversation_id })
                .await
            {
                let _ = this.update(cx, |s, cx| {
                    s.error = Some(e.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Whether the open conversation is running (or waiting on a tool/sub-agent).
    pub fn is_busy(&self, cx: &gpui::App) -> bool {
        self.selected_conversation(cx)
            .and_then(|id| self.summary(&id))
            .is_some_and(|c| {
                matches!(
                    c.status,
                    ConversationSummaryStatus::Running | ConversationSummaryStatus::Waiting
                )
            })
    }
}

/// An open conversation's transcript and stream cursor.
pub struct Thread {
    pub id: String,
    pub transcript: Transcript,
    pub processed_seq: u64,
    pub loaded: bool,
    pub error: Option<String>,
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
            generation: 0,
        }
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
