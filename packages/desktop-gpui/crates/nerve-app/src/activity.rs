//! What a conversation is doing, as the user sees it: one indicator per
//! conversation, shared by the conversation list, centre tabs, project tabs
//! and notifications (the web app's `conversation-activity.ts`).

use gpui::{AnyElement, IntoElement};
use nerve_client::contracts::{
    ConversationSummary, ConversationSummaryPendingInput,
    ConversationSummaryPendingInputVariant0Kind as PendingKind, ConversationSummaryStatus,
};
use nerve_ui::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Indicator {
    /// Waiting for an approval, an answer or a plan review.
    NeedsUser,
    Error,
    Aborted,
    Running,
    /// Idle, but sub-agents or background commands are still working.
    AwaitingAsync,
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
            Indicator::Running => Spinner::new()
                .size(IconSize::XSmall)
                .color(Tone::Info)
                .into_any_element(),
            Indicator::AwaitingAsync => StatusDot::new(Tone::Info).into_any_element(),
            Indicator::Completed => StatusDot::new(Tone::Success).into_any_element(),
            Indicator::Idle => StatusDot::new(Tone::Neutral).into_any_element(),
        }
    }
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
mod tests {
    use super::*;

    fn summary(status: &str, extra: serde_json::Value) -> ConversationSummary {
        let mut base = serde_json::json!({
            "id": "conv_1", "projectId": "proj_1", "title": "T", "status": status,
            "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
            "childCount": 0, "paused": false, "pendingWork": false, "references": [],
            "pendingInput": null, "completedAt": null, "pinnedAt": null,
            "statusClearedAt": null, "lastUserMessageAt": null, "lastParentPromptAt": null,
            "parentConversationId": null, "parentToolCallId": null,

        });
        base.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(base).expect("summary")
    }

    #[test]
    fn most_urgent_prefers_the_user_then_failures_then_running() {
        let running = summary("running", serde_json::json!({}));
        let failed = summary("failed", serde_json::json!({}));
        let done = summary(
            "idle",
            serde_json::json!({"completedAt": "2026-01-01T00:00:00.000Z"}),
        );
        assert_eq!(most_urgent([&done]), Indicator::Idle);
        assert_eq!(most_urgent([&done, &running]), Indicator::Running);
        assert_eq!(most_urgent([&running, &failed]), Indicator::Error);
        let waiting = summary("waiting", serde_json::json!({}));
        assert_eq!(most_urgent([&failed, &waiting]), Indicator::NeedsUser);
    }
}
