//! Who to alert, when and how, free of UI and I/O. A port of the web app's
//! `contracts/…/attention.ts` (edges), `attention-policy.ts`,
//! `conversation-attention.ts` (event text) and `presence-reporter.ts`; see
//! `docs/architecture/conversation-state-and-attention.md`. The native client
//! has no toasts: a user elsewhere in the app gets the sound only, or on
//! Android, as in other phone apps, a system notification.

use std::collections::HashMap;
use std::time::Duration;
use web_time::Instant;

use nerve_client::contracts::{
    ConversationSummary, ConversationSummaryPendingInputVariant0Kind as PendingKind,
    ConversationSummaryStatus as Status,
};

use crate::activity::{ends_with_result, pending_input_title};
use crate::conversation_list::plain_title;

/// No keyboard or pointer input for this long means the user is away.
pub const PRESENCE_IDLE: Duration = Duration::from_secs(60);
pub const SOUND_THROTTLE: Duration = Duration::from_secs(4);
/// Events arriving within this compete for one sound.
pub const SOUND_COALESCE: Duration = Duration::from_millis(100);
pub const MUTE_DURATION: Duration = Duration::from_secs(60 * 60);
/// A user's Stop ends as idle; that edge stays silent for this long.
pub const STOP_SUPPRESSION: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Input(PendingKind),
    Finished,
    Failed,
    Interrupted,
}

impl Kind {
    /// Input over failure over a finished run.
    pub fn urgency(self) -> u8 {
        match self {
            Kind::Input(_) => 2,
            Kind::Failed | Kind::Interrupted => 1,
            Kind::Finished => 0,
        }
    }

    /// The key of this kind's tone in `notifications.events`.
    pub fn sound_event(self) -> &'static str {
        match self {
            Kind::Input(PendingKind::UserInput) => "question",
            Kind::Input(PendingKind::PlanReview) => "planReview",
            Kind::Input(PendingKind::Approval | PendingKind::ConfigurationBlocked) => "approval",
            Kind::Finished => "completed",
            Kind::Failed | Kind::Interrupted => "failed",
        }
    }
}

/// The most urgent edge between two summaries of one root conversation.
fn edge(previous: &ConversationSummary, next: &ConversationSummary) -> Option<Kind> {
    if let Some(input) = &next.pending_input
        && previous.pending_input.as_ref().map(|p| &p.tool_call_id) != Some(&input.tool_call_id)
    {
        return Some(Kind::Input(input.kind));
    }
    if !ends_with_result(previous, next) {
        return None;
    }
    Some(match next.status {
        Status::Failed => Kind::Failed,
        Status::Interrupted => Kind::Interrupted,
        _ => Kind::Finished,
    })
}

/// Root conversations' last summaries and the user's recent Stops. Baselines
/// (list loads, reconnects) only record state, so old state is never
/// replayed.
#[derive(Default)]
pub struct Tracker {
    previous: HashMap<String, ConversationSummary>,
    stops: HashMap<String, Instant>,
}

/// What one summary crossed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observed {
    Quiet,
    /// A finished or interrupted run that followed the user's own Stop.
    Stopped,
    Edge(Kind),
}

impl Tracker {
    /// Records a loaded list. A summary already seen is newer than the list's.
    pub fn seed<'a>(&mut self, rows: impl IntoIterator<Item = &'a ConversationSummary>) {
        for row in rows {
            if row.parent_conversation_id.is_none() {
                self.previous
                    .entry(row.id.clone())
                    .or_insert_with(|| row.clone());
            }
        }
    }

    /// Forgets all baselines; the next summary per conversation is quiet.
    pub fn reset(&mut self) {
        self.previous.clear();
    }

    pub fn forget(&mut self, conversation_id: &str) {
        self.previous.remove(conversation_id);
        self.stops.remove(conversation_id);
    }

    /// The user pressed Stop: the next finished or interrupted edge is silent.
    pub fn note_stop(&mut self, conversation_id: &str, now: Instant) {
        self.stops
            .insert(conversation_id.to_string(), now + STOP_SUPPRESSION);
    }

    /// That Stop never happened.
    pub fn stop_failed(&mut self, conversation_id: &str) {
        self.stops.remove(conversation_id);
    }

    pub fn observe(&mut self, summary: &ConversationSummary, now: Instant) -> Observed {
        // Sub-agents surface through their root's pending input, never directly.
        if summary.parent_conversation_id.is_some() {
            return Observed::Quiet;
        }
        let Some(previous) = self.previous.insert(summary.id.clone(), summary.clone()) else {
            return Observed::Quiet;
        };
        let Some(kind) = edge(&previous, summary) else {
            return Observed::Quiet;
        };
        if matches!(kind, Kind::Finished | Kind::Interrupted)
            && self
                .stops
                .remove(&summary.id)
                .is_some_and(|until| until >= now)
        {
            return Observed::Stopped;
        }
        Observed::Edge(kind)
    }
}

/// Something to tell the user about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: Kind,
    /// The root conversation.
    pub conversation_id: String,
    /// The conversation to open: a sub-agent's own when it is asking.
    pub target: String,
    /// The pending request, for withdrawing its notification once answered.
    pub request: Option<String>,
    pub title: String,
    pub body: String,
}

impl Event {
    pub fn new(kind: Kind, summary: &ConversationSummary, project_name: Option<&str>) -> Self {
        let input = match kind {
            Kind::Input(_) => summary.pending_input.as_ref(),
            _ => None,
        };
        let title = match input {
            Some(input) => plain_title(&pending_input_title(&summary.id, input)),
            None => match kind {
                Kind::Failed => "Agent failed",
                Kind::Interrupted => "Agent interrupted",
                _ => "Agent finished",
            }
            .to_string(),
        };
        let body = [
            project_name.map(str::to_string),
            Some(plain_title(&summary.title)),
        ]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        Event {
            kind,
            conversation_id: summary.id.clone(),
            target: input
                .map_or(&summary.id, |input| &input.conversation_id)
                .clone(),
            request: input.map(|input| input.tool_call_id.clone()),
            title,
            body,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// Looking at the conversation.
    Watching,
    /// Using the app, on something else.
    Elsewhere,
    Away,
}

/// `idle` is the time since the last key or pointer input.
pub fn classify_presence(focused: bool, idle: Duration, viewing: bool) -> Presence {
    if !focused || idle >= PRESENCE_IDLE {
        Presence::Away
    } else if viewing {
        Presence::Watching
    } else {
        Presence::Elsewhere
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    /// A system notification.
    pub system: bool,
    pub sound: bool,
}

/// `phone`: system notifications also show over the app in use.
pub fn decide_delivery(presence: Presence, muted: bool, phone: bool) -> Decision {
    let alert = !muted && presence != Presence::Watching;
    Decision {
        system: alert && (phone || presence == Presence::Away),
        sound: alert,
    }
}

/// At most one sound per [`SOUND_THROTTLE`].
#[derive(Default)]
pub struct SoundThrottle {
    last: Option<Instant>,
}

impl SoundThrottle {
    pub fn try_acquire(&mut self, now: Instant) -> bool {
        if self
            .last
            .is_some_and(|last| now.duration_since(last) < SOUND_THROTTLE)
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}

/// What the daemon was last told (`access.presence.report`), which decides
/// whether it pushes to paired phones. It drops a report with the connection.
#[derive(Default)]
pub struct PresenceReporter {
    /// (active, muted)
    sent: Option<(bool, bool)>,
}

impl PresenceReporter {
    /// The report to send: only a change, or with `force` the current value
    /// again (after a reconnect, when the daemon has forgotten it).
    pub fn sync(&mut self, next: (bool, bool), force: bool) -> Option<(bool, bool)> {
        if !force && self.sent == Some(next) {
            return None;
        }
        self.sent = Some(next);
        Some(next)
    }

    /// Sending `report` failed: the next sync sends it again.
    pub fn failed(&mut self, report: (bool, bool)) {
        if self.sent == Some(report) {
            self.sent = None;
        }
    }
}

#[cfg(test)]
#[path = "tests/policy.rs"]
mod tests;
