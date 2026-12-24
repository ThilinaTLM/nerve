//! The run-activity row's state machine, timers as data. A pure port of the
//! web's `transcript/activity/run-activity.ts` (derivation and stabilizing)
//! and `run-activity-tracker.svelte.ts` (the observation stamps).
//!
//! Time is an argument everywhere (epoch milliseconds), never read here. The
//! row carries a [`RunActivityView`] that changes only when something visible
//! changes in kind (label, open, spinner rate); the text that ticks with the
//! clock (the elapsed timer, the retry countdown) is computed from the view's
//! clocks by [`RunActivityView::elapsed_label`], [`RunActivityView::label_at`]
//! and [`RunActivityView::countdown_fraction`], which the activity view calls
//! from its own timer. [`ActivityTracker::next_wake`] says when the kind can
//! next change.

use crate::background_work::AgentModel;

/// Wait before any label appears, so fast replies never flash the slot.
pub const SHOW_DELAY_MS: i64 = 300;
/// Once an active label is shown, keep it at least this long.
pub const MIN_VISIBLE_MS: i64 = 400;
/// A streaming block that stops growing for this long reads as thinking.
pub const IDLE_STREAM_MS: i64 = 1500;
/// Waits longer than this soften to "Still thinking…".
pub const LONG_WAIT_MS: i64 = 20_000;
/// The elapsed timer only appears once the run is long enough to matter.
pub const TIMER_AFTER_MS: i64 = 3_000;
/// How long the completion cue stays before the slot collapses.
pub const DONE_LINGER_MS: i64 = 2_200;
/// Runs shorter than this finish silently instead of saying "Done".
pub const DONE_MIN_RUN_MS: i64 = 3_000;
/// Collapse transition budget before the row unmounts.
pub const CLOSE_MS: i64 = 300;
/// Slow spinner turn while waiting on the user or asynchronous work.
pub const WAITING_SPINNER_RATE: f32 = 0.4;
/// The rate of the countdown/elapsed clock while the row is mounted
/// (`TICK_MS`): how often a view that shows them should re-read them.
pub const TICK_MS: i64 = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunActivityKind {
    Active,
    Quiet,
    Retry,
    Done,
    Stopped,
    Failed,
    Waiting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityTone {
    Neutral,
    Warning,
    Success,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingKind {
    Agent,
    Command,
}

/// Something the conversation still waits for after its turn ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingWork {
    pub kind: PendingKind,
    pub id: String,
    pub label: String,
    /// The whole command, or the sub-agent's name.
    pub title: String,
    pub model: Option<AgentModel>,
    pub since_ms: Option<i64>,
}

/// An elapsed timer: `m:ss` (`h:mm:ss` from an hour) since `since_ms`, shown from `after_ms` on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElapsedClock {
    pub since_ms: i64,
    pub after_ms: i64,
}

/// A retry backoff: the countdown to `retry_at_ms` out of `delay_ms`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetryClock {
    pub retry_at_ms: Option<i64>,
    pub delay_ms: u64,
    pub attempt: u64,
    pub max_retries: u64,
}

/// `m:ss` (`formatElapsedClock`).
pub fn format_elapsed_clock(ms: i64) -> String {
    let total = (ms.max(0)) / 1000;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// What the activity row shows (`RunActivityView`).
#[derive(Clone, Debug, PartialEq)]
pub struct RunActivityView {
    /// Whether the transcript has the row at all.
    pub mounted: bool,
    /// Expanded (visible) rather than collapsing; a collapsing row stays
    /// mounted for [`CLOSE_MS`].
    pub open: bool,
    pub kind: RunActivityKind,
    /// Identity for label transitions: the text may change within a key.
    pub label_key: Option<String>,
    pub label: Option<String>,
    pub tone: ActivityTone,
    pub retry: Option<RetryClock>,
    pub elapsed: Option<ElapsedClock>,
    /// Chips behind the "Waiting for" label.
    pub pending: Vec<PendingWork>,
    /// Spinner playback rate; 0 pauses it.
    pub spinner_rate: f32,
    /// The provider request has stalled long enough to offer "Retry response".
    pub retry_eligible: bool,
    /// The last run ended unfinished; offer to start the agent loop again.
    pub continuable: bool,
}

impl RunActivityView {
    fn hidden() -> Self {
        Self {
            mounted: false,
            open: false,
            kind: RunActivityKind::Quiet,
            label_key: None,
            label: None,
            tone: ActivityTone::Neutral,
            retry: None,
            elapsed: None,
            pending: Vec::new(),
            spinner_rate: 1.0,
            retry_eligible: false,
            continuable: false,
        }
    }

    /// The elapsed timer text at `now_ms`, once it is due.
    pub fn elapsed_label(&self, now_ms: i64) -> Option<String> {
        let clock = self.elapsed?;
        let elapsed = (now_ms - clock.since_ms).max(0);
        (elapsed >= clock.after_ms).then(|| format_elapsed_clock(elapsed))
    }

    /// The label at `now_ms`: a retry's label counts down the seconds.
    pub fn label_at(&self, now_ms: i64) -> Option<String> {
        let Some(retry) = &self.retry else {
            return self.label.clone();
        };
        let remaining = retry.retry_at_ms.map_or(0, |at| (at - now_ms).max(0));
        let seconds = (remaining + 999) / 1000;
        let attempt = format!("({}/{})", retry.attempt, retry.max_retries);
        Some(if seconds > 0 {
            format!("Provider error · retrying in {seconds}s {attempt}")
        } else {
            format!("Retrying {attempt}…")
        })
    }

    /// The remaining share of the retry delay, 1 → 0.
    pub fn countdown_fraction(&self, now_ms: i64) -> Option<f32> {
        let retry = self.retry.as_ref()?;
        if retry.delay_ms == 0 {
            return Some(0.0);
        }
        let remaining = retry.retry_at_ms.map_or(0, |at| (at - now_ms).max(0));
        Some((remaining as f32 / retry.delay_ms as f32).min(1.0))
    }

    /// Whether the elapsed timer or the countdown needs a ticking clock.
    pub fn needs_clock(&self) -> bool {
        self.mounted && !self.continuable && (self.elapsed.is_some() || self.retry.is_some())
    }
}

/// How the run's last response stands (`TailPhase`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TailPhase {
    Prompt,
    Streaming,
    Settling,
    Tool,
    AwaitingUser,
    AfterTools,
    Thinking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveRunStatus {
    Running,
    Waiting,
    Aborting,
    Retrying,
    Interrupted,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActiveRun {
    pub status: ActiveRunStatus,
    pub started_ms: Option<i64>,
    /// Turns that streamed so far.
    pub turns: usize,
    pub retry: Option<RetryClock>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunOutcomeKind {
    Completed,
    Stopped,
    Failed,
    Interrupted,
}

/// How the last run ended (`ConversationRunOutcome`).
#[derive(Clone, Debug, PartialEq)]
pub struct RunOutcome {
    pub run_id: String,
    pub outcome: RunOutcomeKind,
    pub started_ms: Option<i64>,
    pub ended_ms: Option<i64>,
}

impl RunOutcome {
    fn duration_ms(&self) -> i64 {
        match (self.started_ms, self.ended_ms) {
            (Some(start), Some(end)) => (end - start).max(0),
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompactionActivity {
    Running,
    Stopping,
}

/// Everything [`derive_run_activity`] reads (`RunActivityInput`).
#[derive(Clone, Debug)]
pub struct ActivityInput {
    pub sending: bool,
    pub active_run: Option<ActiveRun>,
    pub last_outcome: Option<RunOutcome>,
    pub stopping: bool,
    /// An authoritative compaction in flight.
    pub compaction: Option<CompactionActivity>,
    pub tail: TailPhase,
    pub now_ms: i64,
    /// When the current run was first seen active.
    pub run_seen_ms: i64,
    /// When the run or tail last visibly changed.
    pub last_change_ms: i64,
    /// When the current outcome was seen ending a run.
    pub outcome_seen_ms: Option<i64>,
    pub pending: Vec<PendingWork>,
    /// When pending work was first seen with no turn running.
    pub waiting_seen_ms: Option<i64>,
    /// When a Stop ended pending work that had no turn running.
    pub stopped_seen_ms: Option<i64>,
}

fn view(
    kind: RunActivityKind,
    key: &str,
    label: impl Into<String>,
    tone: ActivityTone,
) -> RunActivityView {
    RunActivityView {
        mounted: true,
        open: true,
        kind,
        label_key: Some(key.to_string()),
        label: Some(label.into()),
        tone,
        ..RunActivityView::hidden()
    }
}

/// A brief "Done in …" cue for a long run that finished while in view.
fn finished_view(input: &ActivityInput) -> RunActivityView {
    let (Some(outcome), Some(seen)) = (&input.last_outcome, input.outcome_seen_ms) else {
        return RunActivityView::hidden();
    };
    let since = input.now_ms - seen;
    let duration = outcome.duration_ms();
    if duration < DONE_MIN_RUN_MS {
        return if since < CLOSE_MS {
            RunActivityView {
                mounted: true,
                ..RunActivityView::hidden()
            }
        } else {
            RunActivityView::hidden()
        };
    }
    if since >= DONE_LINGER_MS + CLOSE_MS {
        return RunActivityView::hidden();
    }
    RunActivityView {
        open: since < DONE_LINGER_MS,
        ..view(
            RunActivityKind::Done,
            "done",
            format!("Done in {}", format_elapsed_clock(duration)),
            ActivityTone::Success,
        )
    }
}

/// A run that ended unfinished keeps the row open with Continue until the
/// next run starts, however long ago it ended.
fn unfinished_view(outcome: &RunOutcome) -> RunActivityView {
    let duration = format_elapsed_clock(outcome.duration_ms());
    let base = |kind, key: &str, label: String, tone| RunActivityView {
        continuable: true,
        ..view(kind, key, label, tone)
    };
    match outcome.outcome {
        RunOutcomeKind::Stopped => base(
            RunActivityKind::Stopped,
            "stopped",
            format!("Stopped after {duration}"),
            ActivityTone::Neutral,
        ),
        // An interrupted run's end is the daemon's restart, not a real duration.
        RunOutcomeKind::Interrupted => base(
            RunActivityKind::Failed,
            "interrupted",
            "Interrupted".to_string(),
            ActivityTone::Warning,
        ),
        _ => base(
            RunActivityKind::Failed,
            "failed",
            format!("Failed after {duration}"),
            ActivityTone::Warning,
        ),
    }
}

/// Stop acknowledged with the choreography of a stopped run.
fn stopped_waiting_view(input: &ActivityInput) -> RunActivityView {
    let since = input.now_ms - input.stopped_seen_ms.unwrap_or(input.now_ms);
    if since >= DONE_LINGER_MS + CLOSE_MS {
        return RunActivityView::hidden();
    }
    RunActivityView {
        open: since < DONE_LINGER_MS,
        ..view(
            RunActivityKind::Stopped,
            "stopped",
            "Stopped",
            ActivityTone::Neutral,
        )
    }
}

/// A calm, slowly spinning row while asynchronous work outlives the turn.
fn waiting_view(input: &ActivityInput) -> RunActivityView {
    if input.stopping {
        return view(
            RunActivityKind::Active,
            "stopping",
            "Stopping…",
            ActivityTone::Neutral,
        );
    }
    let since = input
        .last_outcome
        .as_ref()
        .and_then(|o| o.ended_ms)
        .or(input.waiting_seen_ms);
    RunActivityView {
        pending: input.pending.clone(),
        elapsed: since.map(|since_ms| ElapsedClock {
            since_ms,
            after_ms: 0,
        }),
        spinner_rate: WAITING_SPINNER_RATE,
        ..view(
            RunActivityKind::Waiting,
            "waiting",
            "Waiting for",
            ActivityTone::Neutral,
        )
    }
}

/// Compaction owns the row while the server reports it in flight. An
/// automatic one keeps the conversation's run clock; a manual one has no run
/// and shows no timer.
fn compaction_view(input: &ActivityInput, stopping: bool) -> RunActivityView {
    let run = input.active_run.as_ref();
    let run_start = run.and_then(|r| r.started_ms).unwrap_or(input.run_seen_ms);
    let (key, label) = if stopping {
        ("compaction-stopping", "Stopping compaction…")
    } else {
        ("compaction", "Compacting context…")
    };
    RunActivityView {
        elapsed: run
            .filter(|r| r.status != ActiveRunStatus::Interrupted)
            .map(|_| ElapsedClock {
                since_ms: run_start,
                after_ms: TIMER_AFTER_MS,
            }),
        ..view(RunActivityKind::Active, key, label, ActivityTone::Neutral)
    }
}

/// The projection of run state into the tail activity row.
pub fn derive_run_activity(input: &ActivityInput) -> RunActivityView {
    let run = input.active_run.as_ref();
    let active = input.sending || run.is_some_and(|r| r.status != ActiveRunStatus::Interrupted);
    if let Some(compaction) = input.compaction {
        return compaction_view(input, compaction == CompactionActivity::Stopping);
    }
    if !active {
        if !input.pending.is_empty() {
            return waiting_view(input);
        }
        if input.stopped_seen_ms.is_some() {
            return stopped_waiting_view(input);
        }
        if let Some(outcome) = &input.last_outcome
            && outcome.outcome != RunOutcomeKind::Completed
        {
            return unfinished_view(outcome);
        }
        return finished_view(input);
    }
    if run.is_some_and(|r| r.status == ActiveRunStatus::Interrupted) {
        return RunActivityView::hidden();
    }

    let now = input.now_ms;
    let run_start = run.and_then(|r| r.started_ms).unwrap_or(input.run_seen_ms);
    let base = RunActivityView {
        open: now - input.run_seen_ms >= SHOW_DELAY_MS,
        elapsed: Some(ElapsedClock {
            since_ms: run_start,
            after_ms: TIMER_AFTER_MS,
        }),
        ..view(RunActivityKind::Quiet, "", "", ActivityTone::Neutral)
    };
    let quiet = |label: Option<&str>| RunActivityView {
        kind: RunActivityKind::Quiet,
        spinner_rate: 0.8,
        label_key: label.map(str::to_string),
        label: label.map(str::to_string),
        ..base.clone()
    };
    if input.stopping || run.is_some_and(|r| r.status == ActiveRunStatus::Aborting) {
        return RunActivityView {
            kind: RunActivityKind::Active,
            label_key: Some("stopping".into()),
            label: Some("Stopping…".into()),
            ..base
        };
    }

    if let Some(run) = run
        && run.status == ActiveRunStatus::Retrying
        && let Some(retry) = run.retry
    {
        return RunActivityView {
            kind: RunActivityKind::Retry,
            label_key: Some(format!("retry:{}", retry.attempt)),
            // The countdown label is computed per tick by `label_at`.
            label: None,
            tone: ActivityTone::Warning,
            retry: Some(retry),
            ..base
        };
    }

    if run.is_some_and(|r| r.status == ActiveRunStatus::Waiting)
        || input.tail == TailPhase::AwaitingUser
    {
        // Human time is open-ended, so no ticking clock while the run is
        // parked on an approval, question or plan review; the spinner keeps a
        // slow turn so the run still reads as alive.
        return RunActivityView {
            elapsed: None,
            spinner_rate: WAITING_SPINNER_RATE,
            ..quiet(Some("Waiting for you"))
        };
    }
    if input.tail == TailPhase::Tool {
        return quiet(None);
    }

    let waited = (now - input.last_change_ms).max(0);
    if matches!(input.tail, TailPhase::Streaming | TailPhase::Settling) && waited < IDLE_STREAM_MS {
        return quiet(None);
    }
    if waited < SHOW_DELAY_MS {
        return quiet(None);
    }

    let long_wait = waited >= LONG_WAIT_MS;
    let label = if long_wait {
        "Still thinking…"
    } else if input.tail == TailPhase::AfterTools {
        "Reading results…"
    } else if run.is_none_or(|r| r.turns == 0) {
        "Starting…"
    } else {
        "Thinking…"
    };
    RunActivityView {
        kind: RunActivityKind::Active,
        label_key: Some(label.to_string()),
        label: Some(label.to_string()),
        spinner_rate: if long_wait { 0.5 } else { 1.0 },
        retry_eligible: long_wait,
        ..base
    }
}

/// A view held for [`MIN_VISIBLE_MS`] so short pauses never flicker a label.
#[derive(Clone, Debug, PartialEq)]
pub struct StableRunActivity {
    pub view: RunActivityView,
    pub active_since_ms: i64,
}

pub fn stabilize_run_activity(
    previous: Option<&StableRunActivity>,
    next: RunActivityView,
    now_ms: i64,
) -> StableRunActivity {
    let prev = previous.map(|p| &p.view);
    if let (Some(previous), Some(prev)) = (previous, prev)
        && prev.kind == RunActivityKind::Active
        && next.mounted
        && next.kind == RunActivityKind::Quiet
        && next.label.is_none()
        && now_ms - previous.active_since_ms < MIN_VISIBLE_MS
    {
        return StableRunActivity {
            view: RunActivityView {
                kind: prev.kind,
                label: prev.label.clone(),
                label_key: prev.label_key.clone(),
                tone: prev.tone,
                spinner_rate: prev.spinner_rate,
                ..next
            },
            active_since_ms: previous.active_since_ms,
        };
    }
    // A row already on screen (Continue) stays open through the next run's
    // show delay instead of collapsing and reopening.
    let mut next = next;
    if prev.is_some_and(|p| p.open)
        && next.mounted
        && !next.open
        && matches!(next.kind, RunActivityKind::Active | RunActivityKind::Quiet)
    {
        next.open = true;
    }
    let became_active = next.kind == RunActivityKind::Active
        && prev.is_none_or(|p| p.kind != RunActivityKind::Active);
    StableRunActivity {
        active_since_ms: if became_active {
            now_ms
        } else {
            previous.map_or(now_ms, |p| p.active_since_ms)
        },
        view: next,
    }
}

/// Cheap identity of "something visibly changed" (`runActivitySignature`):
/// the run, its response revision and the tail row.
pub fn run_signature(run: Option<&ActiveRun>, tail: &str, response_revision: u64) -> String {
    let run = match run {
        Some(run) => format!(
            "{response_revision}:{:?}:{}:{}",
            run.status,
            run.turns,
            run.retry.map_or(0, |r| r.attempt)
        ),
        None => response_revision.to_string(),
    };
    format!("{run}|{tail}")
}

/// What the tracker reads from the conversation each time it is asked.
#[derive(Clone, Debug)]
pub struct ActivitySource {
    pub sending: bool,
    pub active_run: Option<ActiveRun>,
    pub last_outcome: Option<RunOutcome>,
    pub stopping: bool,
    pub compaction: Option<CompactionActivity>,
    pub tail: TailPhase,
    pub pending: Vec<PendingWork>,
    /// Changes whenever the run or the tail visibly changes ([`run_signature`]).
    pub signature: String,
}

/// The client-side observation stamps behind the row: when the run, the last
/// change, an outcome or pending work was first seen. Show, idle and linger
/// timings use these client times; only elapsed and countdowns use the
/// daemon's.
#[derive(Debug, Default)]
pub struct ActivityTracker {
    started: bool,
    run_seen_ms: Option<i64>,
    signature: Option<String>,
    last_change_ms: i64,
    seen_outcome_run: Option<String>,
    outcome_seen_ms: Option<i64>,
    stable: Option<StableRunActivity>,
    waiting_seen_ms: Option<i64>,
    /// Stop pressed while only background work remained: its cue outlives the
    /// request until that work has drained.
    stop_while_waiting: bool,
    stopped_seen_ms: Option<i64>,
}

impl ActivityTracker {
    pub fn view(&self) -> Option<&RunActivityView> {
        self.stable.as_ref().map(|s| &s.view)
    }

    /// Re-derives the row at `now_ms`.
    pub fn update(&mut self, source: &ActivitySource, now_ms: i64) -> &RunActivityView {
        let active = source.sending
            || source
                .active_run
                .as_ref()
                .is_some_and(|r| r.status != ActiveRunStatus::Interrupted);
        if active {
            self.run_seen_ms.get_or_insert(now_ms);
        } else {
            self.run_seen_ms = None;
        }

        if !self.started {
            // Outcomes present at creation belong to runs that ended before
            // this view existed; never replay their completion cue.
            self.started = true;
            self.last_change_ms = now_ms;
            self.seen_outcome_run = source.last_outcome.as_ref().map(|o| o.run_id.clone());
        }
        if self.signature.as_deref() != Some(source.signature.as_str()) {
            self.signature = Some(source.signature.clone());
            self.last_change_ms = now_ms;
        }

        let outcome_run = source.last_outcome.as_ref().map(|o| o.run_id.clone());
        if outcome_run != self.seen_outcome_run {
            self.outcome_seen_ms = outcome_run.as_ref().map(|_| now_ms);
            self.seen_outcome_run = outcome_run;
        }

        if !active && !source.pending.is_empty() {
            self.waiting_seen_ms.get_or_insert(now_ms);
        } else {
            self.waiting_seen_ms = None;
        }

        if active {
            self.stop_while_waiting = false;
            self.stopped_seen_ms = None;
        } else if source.stopping && !source.pending.is_empty() {
            self.stop_while_waiting = true;
        } else if self.stop_while_waiting && source.pending.is_empty() {
            self.stop_while_waiting = false;
            self.stopped_seen_ms = Some(now_ms);
        }

        let derived = derive_run_activity(&ActivityInput {
            sending: source.sending,
            active_run: source.active_run.clone(),
            last_outcome: source.last_outcome.clone(),
            stopping: source.stopping,
            compaction: source.compaction,
            tail: source.tail,
            now_ms,
            run_seen_ms: self.run_seen_ms.unwrap_or(now_ms),
            last_change_ms: self.last_change_ms,
            outcome_seen_ms: self.outcome_seen_ms,
            pending: source.pending.clone(),
            waiting_seen_ms: self.waiting_seen_ms,
            stopped_seen_ms: self.stopped_seen_ms,
        });
        let stable = stabilize_run_activity(self.stable.as_ref(), derived, now_ms);
        &self.stable.insert(stable).view
    }

    /// The next time (epoch ms) after `now_ms` at which the derived view can
    /// change without an input changing: show delay, idle thresholds, the
    /// minimum label time and the end of a completion cue. `None` when the
    /// view is settled until the next input.
    pub fn next_wake(&self, now_ms: i64) -> Option<i64> {
        let mut candidates = Vec::new();
        if let Some(seen) = self.run_seen_ms {
            candidates.push(seen + SHOW_DELAY_MS);
        }
        for threshold in [SHOW_DELAY_MS, IDLE_STREAM_MS, LONG_WAIT_MS] {
            if self.run_seen_ms.is_some() {
                candidates.push(self.last_change_ms + threshold);
            }
        }
        if let Some(stable) = &self.stable
            && stable.view.kind == RunActivityKind::Active
        {
            candidates.push(stable.active_since_ms + MIN_VISIBLE_MS);
        }
        for seen in [self.outcome_seen_ms, self.stopped_seen_ms]
            .into_iter()
            .flatten()
        {
            candidates.extend([
                seen + CLOSE_MS,
                seen + DONE_LINGER_MS,
                seen + DONE_LINGER_MS + CLOSE_MS,
            ]);
        }
        candidates.into_iter().filter(|at| *at > now_ms).min()
    }
}

#[cfg(test)]
#[path = "tests/activity.rs"]
mod tests;
