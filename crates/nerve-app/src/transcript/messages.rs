//! Messages, notices and the activity row: what the reducer derives from user
//! messages, system events, compaction and the conversation's queue and run
//! state (the web's `core-transcript.adapter.ts`, `timeline.ts` and
//! `TranscriptList.svelte` row assembly).

use std::collections::{HashMap, HashSet};

use chrono::DateTime;
use nerve_client::contracts::{
    AsyncBash, AsyncBashStatus, CompactionOperation, CompactionOperationStatus, ConversationEvent,
    ConversationEventAssistantMessagePayload as AssistantPayload, ConversationSummary,
    ConversationSummaryStatus, QueuedInput, QueuedInputContent,
};
use serde_json::Value;

use crate::background_work::{AgentModel, agent_since, command_summary};

use super::Transcript;
use super::activity::{
    ActiveRun, ActiveRunStatus, ActivitySource, ActivityTracker, CompactionActivity, PendingKind,
    PendingWork, RetryClock, RunOutcome, RunOutcomeKind, TailPhase, run_signature,
};
use super::notice::{
    self, CHECK_IN_PRODUCER, FailureCategory, RunNotice, RunNoticeState, TaskNotice,
    check_in_notice, compaction_event, compaction_operation, fork_notice, normalize_run_failure,
    run_status_notice, system_notice, task_notice,
};
use super::reducer::{NewRow, event_key, meta};
use super::rows::{QueuedState, RowChange, RowKey, RowKind, ToolStatus};

/// What the conversation says about itself besides its events: the queue, the
/// run and the work that outlives it. The hub builds this from the
/// snapshot and its notices.
#[derive(Clone, Debug, Default)]
pub struct RunContext {
    /// The conversation is running or waiting on a tool or sub-agent.
    pub running: bool,
    /// ... and waiting.
    pub waiting: bool,
    /// A stop request is in flight.
    pub stopping: bool,
    pub queue: Vec<QueuedInput>,
    pub compaction: Option<CompactionOperation>,
    pub async_bash: Vec<AsyncBash>,
    pub children: Vec<ConversationSummary>,
}

impl RunContext {
    /// A compaction in flight that no run started.
    fn compacting_alone(&self) -> bool {
        self.compaction.as_ref().is_some_and(|op| {
            op.execution_id.is_none()
                && matches!(
                    op.status,
                    CompactionOperationStatus::Running | CompactionOperationStatus::Stopping
                )
        })
    }
}

/// Sub-agents and background commands the conversation still waits for
/// (`pendingWork` in `agent-team.ts`).
pub fn pending_work(
    children: &[ConversationSummary],
    async_bash: &[AsyncBash],
) -> Vec<PendingWork> {
    let agents = children
        .iter()
        .filter(|child| {
            matches!(
                child.status,
                ConversationSummaryStatus::Running | ConversationSummaryStatus::Waiting
            ) || child.pending_work
        })
        .map(|child| {
            let name = match child.title.trim() {
                "" => "Sub-agent",
                title => title,
            };
            PendingWork {
                kind: PendingKind::Agent,
                id: child.id.clone(),
                label: name.to_string(),
                title: name.to_string(),
                model: AgentModel::of(child),
                since_ms: parse_ms(agent_since(child)),
            }
        });
    let commands = async_bash
        .iter()
        .filter(|task| task.status == AsyncBashStatus::Running)
        .map(|task| PendingWork {
            kind: PendingKind::Command,
            id: task.id.clone(),
            label: command_summary(&task.command),
            title: task.command.trim().to_string(),
            model: None,
            since_ms: parse_ms(&task.started_at),
        });
    agents.chain(commands).collect()
}

/// Milliseconds since the epoch of an RFC 3339 time.
pub fn parse_ms(time: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(time)
        .ok()
        .map(|t| t.timestamp_millis())
}

fn terminal(transition: &str) -> bool {
    matches!(
        transition,
        "completed" | "failed" | "cancelled" | "interrupted"
    )
}

/// The last execution state event.
#[derive(Clone, Debug)]
struct LastExecution {
    transition: String,
    at_ms: Option<i64>,
    run_id: String,
}

#[derive(Default)]
pub(super) struct MessageState {
    ctx: RunContext,
    tracker: ActivityTracker,
    /// The execution the next events belong to: the last `started` event, or
    /// the execution a later state names.
    run: Option<String>,
    started_ms: Option<i64>,
    started: bool,
    last_execution: Option<LastExecution>,
    /// The status went idle while the last execution seen here was still
    /// open: its end event is on its way (see `run_open`).
    awaiting_end: bool,
    /// An execution that was open here while the daemon ran nothing: the head
    /// was rewound or forked to before its end event, so none will come.
    abandoned_run: Option<String>,
    /// (created at, terminal) of every execution state, in order.
    executions: Vec<(String, bool)>,
    /// The backoff of a `retrying` state nothing has followed yet.
    pub(super) retry: Option<RetryClock>,
    /// (created at, input id) of every stored user message.
    user_inputs: Vec<(String, Option<String>)>,
    /// When the user sent the newest stored prompt.
    last_sent: Option<String>,
    /// Input ids whose stored message exists.
    delivered: HashSet<String>,
    /// Every event id on the head path.
    path: HashSet<String>,
    /// Runs with a stored status notice, which hides their failed attempts.
    status_runs: HashSet<String>,
    /// Rows a later status notice of the run removes.
    failed_rows: HashMap<String, Vec<RowKey>>,
    /// Runs whose failed attempt already shows a legacy notice.
    legacy_runs: HashSet<String>,
    /// Background command notices, to learn the command once it is listed.
    tasks: HashMap<RowKey, (String, TaskNotice)>,
}

impl MessageState {
    /// The conversation is running or waiting (tool folds keep recent calls).
    pub(super) fn running(&self) -> bool {
        self.ctx.running
    }
}

/// A user message carries its queued prompt's key, so delivery keeps the row.
fn user_key(id: &str, input_id: Option<&str>) -> RowKey {
    match input_id {
        Some(input_id) => RowKey::Queued {
            input_id: input_id.to_string(),
        },
        None => event_key(id, 0),
    }
}

impl Transcript {
    /// Records what a stored event says about the run before it is reduced.
    pub(super) fn track_event(&mut self, event: &ConversationEvent) {
        let (id, _, _, created_at) = meta(event);
        self.msg.path.insert(id.clone());
        if let ConversationEvent::SystemEvent { .. } = event {
            return;
        }
        // Anything but an execution state means the run went on.
        self.msg.retry = None;
        if let ConversationEvent::UserMessage {
            input_id, payload, ..
        } = event
        {
            let sent = payload.accepted_at.as_ref().unwrap_or(&created_at);
            if self.msg.last_sent.as_ref().is_none_or(|last| last < sent) {
                self.msg.last_sent = Some(sent.clone());
            }
            self.msg.user_inputs.push((created_at, input_id.clone()));
            if let Some(input_id) = input_id {
                self.msg.delivered.insert(input_id.clone());
            }
        }
    }

    /// Whether the stored event is already applied.
    pub(super) fn has_event(&self, id: &str) -> bool {
        self.msg.path.contains(id)
    }

    pub(super) fn user_rows(
        &mut self,
        id: &str,
        input_id: Option<&str>,
        text: &str,
    ) -> Vec<NewRow> {
        vec![(
            user_key(id, input_id),
            RowKind::User {
                text: text.to_string(),
                queued: None,
                event_id: Some(id.to_string()),
            },
        )]
    }

    /// The row of a stored checkpoint.
    pub(super) fn compaction_rows(
        &self,
        id: &str,
        summary: &str,
        tokens_before: u64,
        details: Option<&Value>,
    ) -> Vec<NewRow> {
        vec![(
            event_key(id, 0),
            RowKind::Compaction(compaction_event(summary, tokens_before, details)),
        )]
    }

    /// The notice a system event shows, if any. Execution states update the
    /// run first; a failed, retrying or interrupted one hides the failed
    /// attempts of its run.
    pub(super) fn system_rows(&mut self, id: &str, event: &ConversationEvent) -> Vec<NewRow> {
        let ConversationEvent::SystemEvent {
            payload,
            created_at,
            ..
        } = event
        else {
            return Vec::new();
        };
        let Ok(p) = serde_json::to_value(payload) else {
            return Vec::new();
        };
        let text = p["text"].as_str().unwrap_or_default();
        match p["subtype"].as_str() {
            Some("execution_state") => self.execution_rows(id, created_at, &p),
            Some("task_result") => match p["task"]["kind"].as_str() {
                Some("subagent") => {
                    vec![(event_key(id, 0), RowKind::System(system_notice(text, true)))]
                }
                kind => {
                    let launch = kind == Some("launch");
                    let notice = task_source(&p, launch);
                    let key = event_key(id, 0);
                    let task_id = p["task"]["id"].as_str().unwrap_or_default().to_string();
                    let row = task_row(&notice, &task_id, &self.msg.ctx.async_bash);
                    self.msg.tasks.insert(key.clone(), (task_id, notice));
                    vec![(key, row)]
                }
            },
            Some("fork") => vec![(
                event_key(id, 0),
                RowKind::System(fork_notice(
                    p["sourceConversationId"].as_str().unwrap_or_default(),
                    p["sourceTitle"].as_str().unwrap_or_default(),
                    text,
                )),
            )],
            // Agent-profile bookkeeping is not shown.
            Some("notification")
                if p["producer"]
                    .as_str()
                    .is_some_and(|producer| producer.starts_with("agent-profile:")) =>
            {
                Vec::new()
            }
            Some("user_intervention" | "notification") => {
                let check_in = (p["producer"] == CHECK_IN_PRODUCER)
                    .then(|| check_in_notice(text))
                    .flatten();
                vec![(
                    event_key(id, 0),
                    RowKind::System(check_in.unwrap_or_else(|| system_notice(text, false))),
                )]
            }
            _ => Vec::new(),
        }
    }

    fn execution_rows(&mut self, id: &str, created_at: &str, p: &Value) -> Vec<NewRow> {
        let transition = p["transition"].as_str().unwrap_or_default();
        let at_ms = parse_ms(created_at);
        let run = if transition == "started" {
            id.to_string()
        } else {
            p["executionId"].as_str().unwrap_or(id).to_string()
        };
        if transition == "started" {
            self.msg.started = true;
            self.msg.started_ms = at_ms;
        }
        self.msg.run = Some(run.clone());
        self.msg.retry = None;
        self.msg
            .executions
            .push((created_at.to_string(), terminal(transition)));
        self.msg.last_execution = Some(LastExecution {
            transition: transition.to_string(),
            at_ms,
            run_id: run.clone(),
        });
        if terminal(transition) {
            self.msg.awaiting_end = false;
            self.drafts.clear();
            self.activity = None;
        }

        let exhausted = p["retry"]["exhausted"] == true;
        let state = match transition {
            "retrying" if exhausted => RunNoticeState::RetryExhausted,
            "retrying" => RunNoticeState::Retrying,
            "failed" if exhausted => RunNoticeState::RetryExhausted,
            "failed" => RunNoticeState::Failed,
            "interrupted" => RunNoticeState::Interrupted,
            _ => return Vec::new(),
        };
        if state == RunNoticeState::Retrying {
            let delay = p["retry"]["delayMs"].as_f64().unwrap_or(0.0).max(0.0) as u64;
            self.msg.retry = Some(RetryClock {
                retry_at_ms: at_ms.map(|at| at + delay as i64),
                delay_ms: delay,
                attempt: p["retry"]["attempt"].as_u64().unwrap_or(1),
                max_retries: p["retry"]["maxAttempts"].as_u64().unwrap_or(1),
            });
        }
        self.msg.status_runs.insert(run.clone());
        self.hide_failed_attempts(&run);

        let notice = RunNotice {
            state,
            error_message: p["failure"]["message"]
                .as_str()
                .or_else(|| p["retry"]["error"].as_str())
                .map(str::to_string),
            failure_category: p["failure"]["category"]
                .as_str()
                .and_then(FailureCategory::parse),
            http_status: None,
            attempt: p["retry"]["attempt"].as_u64(),
            max_retries: p["retry"]["maxAttempts"].as_u64(),
        };
        self.run_ids.insert(event_key(id, 0), run);
        vec![(
            event_key(id, 0),
            RowKind::RunStatus(run_status_notice(&notice)),
        )]
    }

    /// Removes the failed attempts of `run` (their text and the legacy
    /// notice); the stored status notice says it better.
    fn hide_failed_attempts(&mut self, run: &str) {
        for key in self.msg.failed_rows.remove(run).unwrap_or_default() {
            self.remove_stored(&key);
        }
    }

    /// Removes a stored row, reporting the splice.
    fn remove_stored(&mut self, key: &RowKey) {
        let Some(&ix) = self.index.get(key) else {
            return;
        };
        if ix >= self.stored_len {
            return;
        }
        self.rows.remove(ix);
        self.index.remove(key);
        self.stored_len -= 1;
        for (at, row) in self.rows.iter().enumerate().skip(ix) {
            self.index.insert(row.key.clone(), at);
        }
        self.pending.push(RowChange::Splice {
            range: ix..ix + 1,
            count: 0,
        });
    }

    /// An assistant message that ended in an error. Its run's status notice
    /// speaks for it: with one the message is hidden; without (data from
    /// before status notices), a failed notice stands in front of its text.
    pub(super) fn failure_rows(
        &mut self,
        event_id: &str,
        turn: Option<&str>,
        payload: &AssistantPayload,
        rows: Vec<NewRow>,
    ) -> Vec<NewRow> {
        let run = self.msg.run.clone().or_else(|| turn.map(str::to_string));
        let text = payload
            .content
            .iter()
            .filter_map(|block| match block {
                nerve_client::contracts::ConversationEventAssistantMessagePayloadContentItem::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        let failure = normalize_run_failure(
            payload
                .error_message
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(&text),
            None,
        );
        let notice = |failure: &notice::NormalizedFailure| {
            let mut notice = RunNotice::new(RunNoticeState::Failed);
            notice.error_message = Some(failure.message.clone());
            notice.failure_category = Some(failure.category);
            notice.http_status = failure.http_status;
            RowKind::RunStatus(run_status_notice(&notice))
        };
        let Some(run) = run else {
            let mut out = rows;
            out.push((event_key(event_id, u32::MAX), notice(&failure)));
            return out;
        };
        if self.msg.status_runs.contains(&run) {
            // Only the message is hidden; its tool calls stay.
            return rows
                .into_iter()
                .filter(|(key, _)| matches!(key, RowKey::Tool(_)))
                .collect();
        }
        let mut out = Vec::new();
        let registry = self.msg.failed_rows.entry(run.clone()).or_default();
        if self.msg.legacy_runs.insert(run.clone()) {
            let key = event_key(&format!("legacy-run-status:{run}"), 0);
            registry.push(key.clone());
            out.push((key, notice(&failure)));
        }
        registry.extend(
            rows.iter()
                .filter(|(key, _)| !matches!(key, RowKey::Tool(_)))
                .map(|(key, _)| key.clone()),
        );
        out.extend(rows);
        out
    }

    // --- the tail: compaction, queued prompts, activity -----------------------

    /// Rows after the stored ones: the live drafts, then the queued prompts
    /// with the compaction in flight, and the activity row.
    pub(super) fn tail_rows(&self) -> Vec<NewRow> {
        let mut out = self.draft_rows();
        // In delivery order: a scheduled compaction waits behind the prompts
        // queued before it.
        let (ahead, behind) = self.queued_tail();
        let answers_first = !ahead.is_empty();
        out.extend(ahead);
        out.extend(self.compaction_tail(answers_first));
        out.extend(behind);
        if let Some(view) = self.msg.tracker.view()
            && view.mounted
        {
            out.push((RowKey::Activity, RowKind::Activity(view.clone())));
        }
        out
    }

    fn is_stored(&self, key: &RowKey) -> bool {
        self.index.get(key).is_some_and(|ix| *ix < self.stored_len)
    }

    /// `answers_first`: prompts ahead of a scheduled one get a step before it.
    fn compaction_tail(&self, answers_first: bool) -> Option<NewRow> {
        let operation = self.msg.ctx.compaction.as_ref()?;
        // "Nothing to compact" has been read once the user goes on.
        if operation.nothing_to_compact == Some(true)
            && self.msg.last_sent.as_ref() > operation.ended_at.as_ref()
        {
            return None;
        }
        let key = event_key(&operation.id, 0);
        // The stored checkpoint replaces its operation.
        if self.is_stored(&key) {
            return None;
        }
        let head = self.head.as_deref();
        let on_path = operation.head_event_id.as_deref() == head
            || operation
                .head_event_id
                .as_ref()
                .is_none_or(|id| self.msg.path.contains(id));
        let mut notice = compaction_operation(operation, on_path)?;
        if answers_first {
            notice.summary = Some("Runs after the agent responds to the prompts above.".into());
        }
        Some((key, RowKind::Compaction(notice)))
    }

    /// Prompts waiting for their turn, oldest first. Queue membership is
    /// delivery state, not necessarily waiting behind work: a prompt that is
    /// about to start shows the normal skin (`promptPresentations`).
    /// Split at a scheduled compaction; the second part follows any other.
    fn queued_tail(&self) -> (Vec<NewRow>, Vec<NewRow>) {
        let compaction = self.msg.ctx.compaction.as_ref();
        // Set only while it is queued.
        let place = compaction.and_then(|op| op.input_sequence);
        let compacting = compaction.is_some_and(|op| {
            matches!(
                op.status,
                CompactionOperationStatus::Running | CompactionOperationStatus::Stopping
            )
        });
        let mut inputs: Vec<&QueuedInput> = self.msg.ctx.queue.iter().collect();
        inputs.sort_by_key(|input| input.acceptance_sequence);
        let blocked = self.tools.values().any(|data| data.state.is_some());
        let (first, rest): (Vec<_>, Vec<_>) = inputs
            .into_iter()
            .enumerate()
            .filter(|(_, input)| input.source.to_string() == "user")
            .filter(|(_, input)| !self.msg.delivered.contains(&input.input_id))
            .filter_map(|(index, input)| {
                let QueuedInputContent::Variant0(text) = &input.content else {
                    return None;
                };
                let executing = self
                    .msg
                    .executions
                    .iter()
                    .take_while(|(at, _)| at.as_str() < input.accepted_at.as_str())
                    .last()
                    .is_some_and(|(_, terminal)| !terminal);
                let delivered_ahead = self.msg.user_inputs.iter().any(|(at, other)| {
                    other.as_deref() != Some(input.input_id.as_str())
                        && at.as_str() >= input.accepted_at.as_str()
                });
                let ahead = place.is_some_and(|place| input.acceptance_sequence < place);
                let waiting = index > 0
                    || executing
                    || blocked
                    || delivered_ahead
                    || compacting
                    || (place.is_some() && !ahead);
                Some((
                    ahead,
                    (
                        RowKey::Queued {
                            input_id: input.input_id.clone(),
                        },
                        RowKind::User {
                            text: text.clone(),
                            queued: Some(QueuedState {
                                input_id: input.input_id.clone(),
                                waiting,
                            }),
                            event_id: None,
                        },
                    ),
                ))
            })
            .partition(|(ahead, _)| *ahead);
        let rows = |part: Vec<(bool, NewRow)>| part.into_iter().map(|(_, row)| row).collect();
        (rows(first), rows(rest))
    }

    /// How the last row the user can see stands, for the activity label.
    /// Open calls speak first, wherever they are: the daemon asks the model
    /// again only once every call of the turn has settled.
    fn tail_phase(&self) -> (TailPhase, String) {
        if let Some(phase) = self.open_tools_phase() {
            return (phase, "open-tools".to_string());
        }
        // A compaction without its checkpoint stays below the run's output.
        let compaction = self.msg.ctx.compaction.as_ref();
        let compaction = compaction
            .map(|op| event_key(&op.id, 0))
            .filter(|key| !self.is_stored(key));
        let last = self.rows.iter().rev().find(|row| {
            compaction.as_ref() != Some(&row.key)
                && !matches!(
                    &row.kind,
                    RowKind::Activity(_)
                        | RowKind::User {
                            queued: Some(_),
                            ..
                        }
                )
        });
        let Some(row) = last else {
            return (TailPhase::Thinking, String::new());
        };
        let phase = match &row.kind {
            RowKind::User { .. } => TailPhase::Prompt,
            RowKind::Text {
                streaming: true, ..
            } => TailPhase::Streaming,
            RowKind::Text { .. } => TailPhase::Settling,
            RowKind::Tool(tool) => match tool.status {
                ToolStatus::AwaitingApproval | ToolStatus::AwaitingInput => TailPhase::AwaitingUser,
                ToolStatus::Drafting | ToolStatus::Pending | ToolStatus::Running => TailPhase::Tool,
                _ => TailPhase::AfterTools,
            },
            RowKind::Fold(_) => TailPhase::AfterTools,
            _ => TailPhase::Thinking,
        };
        (phase, format!("{}:{}", row.key.id_string(), row.version))
    }

    fn open_tools_phase(&self) -> Option<TailPhase> {
        let mut phase = None;
        for (key, _) in self.tools.iter().filter(|(_, data)| data.state.is_some()) {
            let row = self
                .index
                .get(&RowKey::Tool(key.clone()))
                .map(|&ix| &self.rows[ix].kind);
            match row {
                Some(RowKind::Tool(tool)) if tool.status.is_settled() => {}
                Some(RowKind::Tool(tool))
                    if matches!(
                        tool.status,
                        ToolStatus::AwaitingApproval | ToolStatus::AwaitingInput
                    ) =>
                {
                    return Some(TailPhase::AwaitingUser);
                }
                _ => phase = Some(TailPhase::Tool),
            }
        }
        phase
    }

    /// Whether the run is still going as far as the activity row is
    /// concerned. The daemon publishes a finished run's status before the
    /// event that ends it, so an idle status can arrive while the last
    /// execution seen here is still open; like the daemon's own status rule,
    /// an open execution counts as running until its end event arrives, so
    /// the row moves straight to its completion cue instead of vanishing and
    /// coming back.
    fn run_open(&self) -> bool {
        self.msg.ctx.running || (self.msg.awaiting_end && self.execution_open())
    }

    fn execution_open(&self) -> bool {
        self.msg
            .last_execution
            .as_ref()
            .is_some_and(|last| !terminal(&last.transition))
    }

    fn execution_abandoned(&self) -> bool {
        self.msg
            .last_execution
            .as_ref()
            .is_some_and(|last| self.msg.abandoned_run.as_ref() == Some(&last.run_id))
    }

    fn activity_source(&self) -> ActivitySource {
        let ctx = &self.msg.ctx;
        let running = self.run_open();
        let (tail, tail_key) = self.tail_phase();
        // A compaction outside a run has no run clock to show.
        let active_run = (running && !ctx.compacting_alone()).then(|| {
            let retry = self.msg.retry;
            ActiveRun {
                status: match (retry, ctx.waiting) {
                    (Some(_), _) => ActiveRunStatus::Retrying,
                    (None, true) => ActiveRunStatus::Waiting,
                    (None, false) => ActiveRunStatus::Running,
                },
                started_ms: self.msg.started_ms,
                turns: self
                    .drafts
                    .keys()
                    .map(|(turn, _)| turn)
                    .collect::<HashSet<_>>()
                    .len(),
                retry,
            }
        });
        let last_outcome = (!running && self.msg.started)
            .then(|| {
                let last = self.msg.last_execution.as_ref()?;
                terminal(&last.transition).then(|| RunOutcome {
                    run_id: last.run_id.clone(),
                    outcome: match last.transition.as_str() {
                        "completed" => RunOutcomeKind::Completed,
                        "cancelled" => RunOutcomeKind::Stopped,
                        "interrupted" => RunOutcomeKind::Interrupted,
                        _ => RunOutcomeKind::Failed,
                    },
                    started_ms: self.msg.started_ms,
                    ended_ms: last.at_ms,
                })
            })
            .flatten();
        let compaction = ctx.compaction.as_ref().and_then(|op| match op.status {
            CompactionOperationStatus::Running => Some(CompactionActivity::Running),
            CompactionOperationStatus::Stopping => Some(CompactionActivity::Stopping),
            _ => None,
        });
        ActivitySource {
            sending: running,
            signature: run_signature(active_run.as_ref(), &tail_key, 0),
            active_run,
            last_outcome,
            stopping: ctx.stopping,
            compaction,
            tail,
            pending: pending_work(&ctx.children, &ctx.async_bash),
        }
    }

    /// Takes the conversation's queue and run state and re-derives the tail
    /// rows (queued prompts, compaction in flight, activity) at `now_ms`.
    pub fn sync(&mut self, ctx: RunContext, now_ms: i64) -> Vec<RowChange> {
        // A compaction outside a run makes the status running without any
        // execution events, so it must not revive an execution left open.
        let compacting_alone = ctx.compacting_alone();
        let idle = !ctx.running && !self.msg.ctx.running && !self.msg.awaiting_end;
        if (idle || compacting_alone) && self.execution_open() {
            self.msg.abandoned_run = self.msg.last_execution.as_ref().map(|e| e.run_id.clone());
        }
        if ctx.running {
            self.msg.awaiting_end = false;
        } else if self.msg.ctx.running && self.execution_open() && !self.execution_abandoned() {
            self.msg.awaiting_end = true;
        }
        self.msg.ctx = ctx;
        self.refresh(now_ms)
    }

    /// Re-derives the activity row at `now_ms`: the time-driven changes
    /// (show delay, idle label, linger). Call it at [`Self::activity_wake`].
    pub fn tick(&mut self, now_ms: i64) -> Vec<RowChange> {
        self.refresh(now_ms)
    }

    /// The next time (epoch ms) the activity row can change on its own.
    pub fn activity_wake(&self, now_ms: i64) -> Option<i64> {
        self.msg.tracker.next_wake(now_ms)
    }

    fn refresh(&mut self, now_ms: i64) -> Vec<RowChange> {
        let start = self.pending.len();
        let source = self.activity_source();
        self.msg.tracker.update(&source, now_ms);
        self.refresh_tasks();
        self.reconcile_drafts();
        self.pending[start..].to_vec()
    }

    /// A background command's notice learns its command once the snapshot lists it.
    fn refresh_tasks(&mut self) {
        if self.msg.tasks.is_empty() {
            return;
        }
        let mut updates = Vec::new();
        for (key, (task_id, source)) in &self.msg.tasks {
            let row = task_row(source, task_id, &self.msg.ctx.async_bash);
            if let Some(&ix) = self.index.get(key)
                && self.rows[ix].kind != row
            {
                updates.push((ix, row));
            }
        }
        for (ix, kind) in updates {
            self.clock += 1;
            let row = std::rc::Rc::make_mut(&mut self.rows[ix]);
            row.kind = kind;
            row.version = self.clock;
            self.pending.push(RowChange::Updated(ix));
        }
    }
}

/// The notice fields of a stored `task_result` payload.
fn task_source(p: &Value, launch: bool) -> TaskNotice {
    let outcome = p["outcome"].as_str().map(str::to_string);
    let text = p["text"].as_str().unwrap_or_default();
    let exit_code = p["task"]["exitCode"].as_i64();
    if launch {
        TaskNotice {
            launch: true,
            task_id: p["task"]["id"].as_str().map(str::to_string),
            task_name: p["task"]["name"].as_str().map(str::to_string),
            event: outcome.clone(),
            status: outcome,
            exit_code,
            command: p["task"]["command"].as_str().map(str::to_string),
            // The first line restates the name, run, command and status for the agent.
            output: Some(match text.split_once('\n') {
                Some((_, rest)) => rest.to_string(),
                None => String::new(),
            }),
            ..TaskNotice::default()
        }
    } else {
        TaskNotice {
            task_id: p["task"]["id"].as_str().map(str::to_string),
            event: outcome.clone(),
            status: outcome,
            exit_code,
            output: Some(text.to_string()),
            ..TaskNotice::default()
        }
    }
}

/// A command's notice, with the command from the snapshot's listing.
fn task_row(source: &TaskNotice, task_id: &str, async_bash: &[AsyncBash]) -> RowKind {
    let mut source = source.clone();
    if !source.launch
        && let Some(bash) = async_bash.iter().find(|bash| bash.id == task_id)
    {
        source.command_preview = bash.command.split('\n').next().map(str::to_string);
        source.command = Some(bash.command.clone());
    }
    RowKind::Task(task_notice(&source))
}

#[cfg(test)]
#[path = "tests/messages.rs"]
mod tests;
