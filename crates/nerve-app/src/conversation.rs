//! An open conversation: its state ([`Conversation`]) and its transcript
//! ([`TranscriptModel`]). They are separate models because a running turn
//! changes the transcript many times a second and the rest rarely, so views
//! that show only a conversation's state must not observe the transcript.

use std::rc::Rc;
use std::time::Duration;

use gpui::{AppContext, Context, Entity, Task};
use nerve_client::contracts::operations::ConversationGetTree;
use nerve_client::contracts::{
    AsyncBash, AsyncBashStatus, CompactionOperation, ConversationEvent, ConversationSummary,
    ConversationSummaryStatus, LiveDelta, QueuedInput,
};
use nerve_client::contracts::{ConversationGetTreeParams, ConversationSnapshot};
use nerve_client::{StreamEvent, conversation_stream};

use crate::branches::{Branches, SetAside};
use crate::hub::DaemonAccess;
use crate::load_timing::LoadTiming;
use crate::model::assign;
use crate::transcript::{ContextTokens, RowChange, RunContext, Transcript};

/// The user went to another branch: the heads before and after.
pub struct Switched {
    pub from: String,
    pub to: String,
}

pub struct Conversation {
    pub id: String,
    pub transcript: Entity<TranscriptModel>,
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
    /// This conversation's addition to the system prompt.
    pub instructions: Option<String>,
    pub compaction: Option<CompactionOperation>,
    /// A stop request is in flight.
    pub stopping: bool,
    /// The context the latest response used, copied from the transcript.
    pub context: Option<ContextTokens>,
    /// Every branch. It may lag behind the transcript while a run writes.
    pub branches: Option<Rc<Branches>>,
    pub branches_failed: bool,
    branches_task: Option<Task<()>>,
    /// What follows the head on other branches, after a rewind.
    pub set_aside: Option<SetAside>,
    pub switched: Option<Switched>,
    /// A message of yours the transcript should show, once it has it.
    pub reveal: Option<String>,
    /// A message of yours the History tab should show.
    pub graph_at: Option<String>,
    /// Counts loads, so that only the latest one applies.
    generation: u64,
}

impl Conversation {
    pub fn new(id: String, cx: &mut Context<Self>) -> Self {
        Self {
            id,
            transcript: cx.new(|_| TranscriptModel::default()),
            loaded: false,
            error: None,
            queue: Vec::new(),
            async_bash: Vec::new(),
            children: Vec::new(),
            working_directory: String::new(),
            instructions: None,
            compaction: None,
            stopping: false,
            context: None,
            branches: None,
            branches_failed: false,
            branches_task: None,
            set_aside: None,
            switched: None,
            reveal: None,
            graph_at: None,
            generation: 0,
        }
    }

    /// A loaded conversation with a ready transcript, for the fixtures.
    pub fn with_transcript(id: String, transcript: Transcript, cx: &mut Context<Self>) -> Self {
        let mut this = Self::new(id, cx);
        this.loaded = true;
        this.change_transcript(cx, |t| *t = transcript);
        this
    }

    /// Whether a load was ever started. A tab that was not shown yet has none.
    pub fn is_requested(&self) -> bool {
        self.generation > 0
    }

    /// Starts a load; returns the generation [`Self::load`] and
    /// [`Self::load_failed`] take.
    pub fn start_load(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    /// Shows the newest events while the older ones of a first load are
    /// fetched. A reload keeps showing what it replaces.
    pub fn preview(
        &mut self,
        generation: u64,
        snapshot: &ConversationSnapshot,
        newest: &[ConversationEvent],
        status: Option<ConversationSummaryStatus>,
        cx: &mut Context<Self>,
    ) {
        if self.generation != generation || self.loaded {
            return;
        }
        let transcript = Transcript::loaded(
            newest.to_vec(),
            snapshot.conversation.head_event_id.clone(),
            snapshot.tool_calls.clone(),
        );
        self.transcript.update(cx, |t, cx| {
            t.partial = true;
            t.change(cx, |t| *t = transcript);
        });
        self.take_snapshot(snapshot.clone());
        self.error = None;
        self.sync_run(status, cx);
        cx.notify();
    }

    /// Takes what a snapshot says beside the history.
    fn take_snapshot(&mut self, snapshot: ConversationSnapshot) {
        self.queue = snapshot.queue;
        self.async_bash = snapshot.async_bash;
        self.children = snapshot.children;
        self.working_directory = snapshot.config.working_directory;
        self.instructions = snapshot.config.instructions.flatten();
        self.compaction = snapshot.compaction.flatten();
    }

    /// Replaces everything with a loaded snapshot and history (newest first).
    /// False when a later load has started.
    pub fn load(
        &mut self,
        generation: u64,
        (snapshot, history): (ConversationSnapshot, Vec<ConversationEvent>),
        mut timing: LoadTiming,
        status: Option<ConversationSummaryStatus>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.generation != generation {
            return false;
        }
        let transcript = Transcript::loaded(
            history,
            snapshot.conversation.head_event_id.clone(),
            snapshot.tool_calls.clone(),
        );
        timing.reduced(transcript.len());
        self.transcript.update(cx, |t, cx| {
            t.partial = false;
            t.processed_seq = snapshot.last_sequence;
            t.load_timing = Some(timing);
            t.change(cx, |t| *t = transcript);
        });
        self.take_snapshot(snapshot);
        self.loaded = true;
        self.error = None;
        self.sync_context(cx);
        self.sync_run(status, cx);
        self.sync_set_aside(cx);
        self.load_branches(cx);
        cx.notify();
        true
    }

    pub fn load_failed(&mut self, generation: u64, error: String, cx: &mut Context<Self>) {
        if self.generation == generation && assign(&mut self.error, Some(error)) {
            cx.notify();
        }
    }

    /// Applies `change`, which returns whether it changed anything, then
    /// brings the transcript up to date with the result and `status`.
    pub fn change(
        &mut self,
        status: Option<ConversationSummaryStatus>,
        change: impl FnOnce(&mut Self) -> bool,
        cx: &mut Context<Self>,
    ) {
        if change(self) {
            cx.notify();
        }
        if self.loaded {
            self.sync_run(status, cx);
        }
    }

    /// Hands the transcript the conversation's run and queue state: its queued
    /// prompts, compaction in flight and activity row follow from it.
    pub fn sync_run(&mut self, status: Option<ConversationSummaryStatus>, cx: &mut Context<Self>) {
        let waiting = status == Some(ConversationSummaryStatus::Waiting);
        let running = waiting || status == Some(ConversationSummaryStatus::Running);
        if !running && assign(&mut self.stopping, false) {
            cx.notify();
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
        self.change_transcript(cx, |t| t.sync(ctx, now_ms()));
    }

    pub fn change_transcript<R>(
        &self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Transcript) -> R,
    ) -> R {
        self.transcript.update(cx, |t, cx| t.change(cx, change))
    }

    /// Applies sequenced stream events. Returns true on a sequence gap, when
    /// the caller must reload.
    pub fn apply_stream(
        &mut self,
        stream: &str,
        events: Vec<StreamEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        if stream != conversation_stream(&self.id) || !self.loaded {
            return false;
        }
        let asked = events.iter().any(|e| {
            e.event_type == "conversation.event"
                && e.data.get("type").and_then(|t| t.as_str()) == Some("user_message")
        });
        let gap = self
            .transcript
            .update(cx, |t, cx| t.apply_stream(stream, events, cx));
        if self.sync_context(cx) | self.sync_set_aside(cx) {
            cx.notify();
        }
        // It may have started a branch.
        if asked && !gap {
            self.load_branches(cx);
        }
        gap
    }

    fn sync_context(&mut self, cx: &Context<Self>) -> bool {
        let context = self.transcript.read(cx).transcript().context_tokens();
        assign(&mut self.context, context)
    }

    /// Loads every branch; a load under way starts over.
    pub fn load_branches(&mut self, cx: &mut Context<Self>) {
        // Fixtures have no daemon.
        let Some(client) = cx.try_global::<DaemonAccess>().map(|d| d.client.clone()) else {
            return;
        };
        let params = ConversationGetTreeParams {
            conversation_id: self.id.clone(),
        };
        self.branches_task = Some(cx.spawn(async move |this, cx| {
            let loaded = client.request::<ConversationGetTree>(&params).await;
            let _ = this.update(cx, |this, cx| {
                this.branches_task = None;
                this.branches_failed = loaded.is_err();
                match loaded {
                    Ok(nodes) => {
                        this.branches = Some(Rc::new(Branches::new(nodes.0)));
                        this.sync_set_aside(cx);
                    }
                    Err(e) => tracing::warn!(conversation_id = %this.id, "could not load the branches: {e}"),
                }
                cx.notify();
            });
        }));
    }

    fn sync_set_aside(&mut self, cx: &Context<Self>) -> bool {
        let head = self.transcript.read(cx).transcript().head();
        let set_aside = (self.branches.as_ref())
            .zip(head)
            .and_then(|(branches, head)| branches.set_aside(head));
        assign(&mut self.set_aside, set_aside)
    }

    pub fn has_stoppable_work(&self) -> bool {
        has_stoppable_work(&self.async_bash, &self.children)
    }
}

/// Running background commands or sub-agents still at work (running,
/// waiting, or idle on their own background work).
pub fn has_stoppable_work(async_bash: &[AsyncBash], children: &[ConversationSummary]) -> bool {
    async_bash
        .iter()
        .any(|c| c.status == AsyncBashStatus::Running)
        || children.iter().any(|c| {
            c.pending_work
                || matches!(
                    c.status,
                    ConversationSummaryStatus::Running | ConversationSummaryStatus::Waiting
                )
        })
}

/// A conversation's transcript and its position in the event stream.
#[derive(Default)]
pub struct TranscriptModel {
    transcript: Transcript,
    /// Only the newest events are there yet ([`Conversation::preview`]).
    pub partial: bool,
    pub processed_seq: u64,
    /// Load measurements until the first paint reports them (`NERVE_GPUI_FRAME_STATS`).
    pub load_timing: Option<LoadTiming>,
    /// Wakes the activity row at a time (epoch ms) when its timers are due.
    wake: Option<(i64, Task<()>)>,
}

impl TranscriptModel {
    pub fn transcript(&self) -> &Transcript {
        &self.transcript
    }

    /// Changes the transcript; notifies when that left something to show.
    pub fn change<R>(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Transcript) -> R,
    ) -> R {
        let state = |t: &Transcript| (t.epoch(), t.running());
        let before = state(&self.transcript);
        let result = change(&mut self.transcript);
        self.schedule_wake(cx);
        if self.transcript.has_changes() || state(&self.transcript) != before {
            cx.notify();
        }
        result
    }

    /// Takes the row changes the view has not applied yet.
    pub fn take_changes(&mut self) -> Vec<RowChange> {
        self.transcript.take_changes()
    }

    pub fn apply_live(&mut self, delta: LiveDelta, cx: &mut Context<Self>) {
        self.change(cx, |t| {
            t.apply_live(delta);
            // Output is a visible change for the activity row.
            t.tick(now_ms());
        });
    }

    /// Arms the timer for the activity row's next time-driven change.
    fn schedule_wake(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        let due = self.transcript.activity_wake(now);
        if due.is_some() && due == self.wake.as_ref().map(|(at, _)| *at) {
            return;
        }
        self.wake = due.map(|due| {
            let delay = Duration::from_millis((due - now).max(1) as u64);
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update(cx, |t, cx| {
                    t.wake = None;
                    t.change(cx, |t| t.tick(now_ms()));
                });
            });
            (due, task)
        });
    }

    fn apply_stream(
        &mut self,
        stream: &str,
        events: Vec<StreamEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut stored = Vec::new();
        let mut gap = false;
        for event in events {
            if event.seq <= self.processed_seq {
                continue;
            }
            if event.seq != self.processed_seq + 1 {
                tracing::warn!(
                    stream,
                    "stream gap: {} after {}",
                    event.seq,
                    self.processed_seq
                );
                gap = true;
                break;
            }
            self.processed_seq = event.seq;
            if event.event_type == "conversation.event" {
                match serde_json::from_value::<ConversationEvent>(event.data) {
                    Ok(event) => stored.push(event),
                    Err(e) => {
                        tracing::error!(stream, "undecodable conversation event: {e}")
                    }
                }
            }
        }
        self.change(cx, |t| {
            for event in stored {
                t.append(event);
            }
        });
        gap
    }
}

/// Milliseconds since the epoch, for the activity row's timers.
fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
