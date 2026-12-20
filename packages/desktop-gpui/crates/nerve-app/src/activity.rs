//! What a conversation is doing, as the user sees it: one indicator per
//! conversation, shared by the conversation list, centre tabs, project tabs
//! and notifications (the web app's `conversation-activity.ts`).

use gpui::{AnyElement, IntoElement};
use nerve_client::contracts::{
    ConversationSummary, ConversationSummaryPendingInput,
    ConversationSummaryPendingInputVariant0Kind as PendingKind, ConversationSummaryStatus,
};
use nerve_ui::prelude::*;

/// A state dot (the web's `StatusDot` `sm`). Running pulses rather than
/// spins, wherever a conversation shows its state.
const DOT: gpui::Rems = gpui::rems(0.5);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Indicator {
    /// Waiting for an approval, an answer or a plan review.
    NeedsUser,
    Error,
    Aborted,
    Running,
    /// Idle, but sub-agents or background commands are still working.
    AwaitingAsync,
    /// Finished, failed or stopped while the user was elsewhere, not yet
    /// opened (session-only; see `Store::unseen`).
    ResultReady,
    Completed,
    Idle,
}

impl Indicator {
    pub fn of(summary: &ConversationSummary) -> Self {
        use ConversationSummaryStatus as S;
        if summary.status == S::Waiting || summary.pending_input.is_some() {
            Indicator::NeedsUser
        } else if summary.status == S::Failed {
            Indicator::Error
        } else if summary.status == S::Running {
            Indicator::Running
        } else if summary.pending_work {
            Indicator::AwaitingAsync
        } else if summary.status == S::Interrupted {
            Indicator::Aborted
        } else if summary.completed_at.is_some() {
            Indicator::Completed
        } else {
            Indicator::Idle
        }
    }

    /// An unseen result turns a quiet conversation into [`Indicator::ResultReady`].
    pub fn with_unseen(self, unseen: bool) -> Self {
        if unseen && matches!(self, Indicator::Idle | Indicator::Completed) {
            Indicator::ResultReady
        } else {
            self
        }
    }

    /// Waiting on the user, failed or interrupted.
    pub fn needs_attention(self) -> bool {
        matches!(
            self,
            Indicator::NeedsUser | Indicator::Error | Indicator::Aborted
        )
    }

    /// Quiet states show no glyph on a project.
    pub fn is_quiet(self) -> bool {
        matches!(self, Indicator::Idle | Indicator::Completed)
    }

    pub fn label(self) -> &'static str {
        match self {
            Indicator::NeedsUser => "Needs your attention",
            Indicator::Error => "Agent failed",
            Indicator::Aborted => "Interrupted",
            Indicator::Running => "Agent running",
            Indicator::AwaitingAsync => "Waiting for sub-agents or commands",
            Indicator::ResultReady => "Finished",
            Indicator::Completed => "Completed",
            Indicator::Idle => "Idle",
        }
    }

    pub fn glyph(self) -> AnyElement {
        match self {
            Indicator::NeedsUser => Icon::new(IconName::Bell)
                .size(IconSize::XSmall)
                .color(Tone::Warning)
                .into_any_element(),
            Indicator::Error => Icon::new(IconName::TriangleAlert)
                .size(IconSize::XSmall)
                .color(Tone::Destructive)
                .into_any_element(),
            Indicator::Aborted => Icon::new(IconName::CircleDot)
                .size(IconSize::XSmall)
                .color(Tone::Destructive)
                .into_any_element(),
            Indicator::Running => StatusDot::new(Tone::Info)
                .size(DOT)
                .pulse(true)
                .into_any_element(),
            Indicator::AwaitingAsync => StatusDot::new(Tone::Info).size(DOT).into_any_element(),
            Indicator::ResultReady => StatusDot::new(Tone::Success).size(DOT).into_any_element(),
            Indicator::Completed => StatusDot::new(Tone::Success).size(DOT).into_any_element(),
            Indicator::Idle => StatusDot::new(Tone::Neutral).size(DOT).into_any_element(),
        }
    }
}

/// Whether `next` ends a run with a result the user should see: it
/// finished (nothing left running), failed or was interrupted (the web app's
/// attention edges, without the input edge).
pub fn ends_with_result(previous: &ConversationSummary, next: &ConversationSummary) -> bool {
    use ConversationSummaryStatus as S;
    let busy =
        |c: &ConversationSummary| matches!(c.status, S::Running | S::Waiting) || c.pending_work;
    let finished = busy(previous)
        && next.status == S::Idle
        && !next.pending_work
        && next.pending_input.is_none();
    let failed = next.status == S::Failed && previous.status != S::Failed;
    let interrupted = next.status == S::Interrupted && previous.status != S::Interrupted;
    finished || failed || interrupted
}

/// The most urgent indicator among `conversations` (`Idle` when none).
pub fn most_urgent<'a>(
    conversations: impl IntoIterator<Item = &'a ConversationSummary>,
) -> Indicator {
    conversations
        .into_iter()
        .map(Indicator::of)
        .filter(|i| !i.is_quiet())
        .min()
        .unwrap_or(Indicator::Idle)
}

/// "Approval needed", or "<sub-agent> · approval needed" when a descendant asked.
pub fn pending_input_title(root_id: &str, pending: &ConversationSummaryPendingInput) -> String {
    let text = match pending.kind {
        PendingKind::Approval | PendingKind::ConfigurationBlocked => "Approval needed",
        PendingKind::UserInput => "Question for you",
        PendingKind::PlanReview => "Plan ready for review",
    };
    if pending.conversation_id == root_id {
        text.to_string()
    } else {
        let mut lower = text.to_string();
        lower[..1].make_ascii_lowercase();
        format!("{} · {lower}", pending.conversation_title)
    }
}

#[cfg(test)]
#[path = "tests/activity.rs"]
mod tests;
