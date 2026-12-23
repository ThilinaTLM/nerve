//! The notices about `agent.json` at the top of a layered page (the web's
//! `ProjectCapabilityTrustNotice`): unavailable, or waiting and declined with
//! the decision. General also shows the user's file, and a trusted project
//! file while its column is shown.

use gpui::{AnyElement, App, Entity, IntoElement, SharedString};
use nerve_client::contracts::TrustState;
use nerve_ui::components::Callout;
use nerve_ui::prelude::*;

use crate::settings::documents::{AgentDocument, AgentDocuments};
use crate::settings::layered::Layer;
use crate::trust::TrustDecisionActions;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentNotices {
    /// General, which owns the files.
    General { columns: bool },
    /// Another layered page: each file while it is not trusted.
    Page,
}

pub fn agent_notices(
    documents: &Entity<AgentDocuments>,
    on: AgentNotices,
    cx: &App,
) -> Vec<AnyElement> {
    let layers: &[Layer] = match on {
        AgentNotices::General { .. } => &[Layer::User, Layer::Project],
        AgentNotices::Page => &[Layer::User, Layer::Project],
    };
    let show_trusted = matches!(on, AgentNotices::General { columns: true });
    layers
        .iter()
        .filter_map(|&layer| notice(documents, layer, show_trusted, cx))
        .collect()
}

fn notice(
    documents: &Entity<AgentDocuments>,
    layer: Layer,
    show_trusted: bool,
    cx: &App,
) -> Option<AnyElement> {
    let state = documents.read(cx);
    let name = |part: &str| SharedString::from(format!("{part}-{}", layer as u8));
    let digest = match state.document(layer)? {
        AgentDocument::Unavailable { codes } => {
            let title = format!(
                "Configuration is unavailable: {}. Review and preview a repair, then reload. \
                 Dismissal never repairs or grants trust.",
                codes.join(", ")
            );
            let entity = documents.clone();
            return Some(
                Callout::new(name("agent-notice"), Tone::Warning, title)
                    .action(
                        Button::new(name("agent-reload"), "Reload")
                            .style(ButtonStyle::Outlined)
                            .size(ControlSize::Small)
                            .on_click(move |_, _, cx| {
                                entity.update(cx, |s, cx| s.reload(layer, cx))
                            }),
                    )
                    .into_any_element(),
            );
        }
        AgentDocument::Available { digest, .. } | AgentDocument::Unshown { digest } => digest,
    };
    let trust = state.trust(layer, cx)?;
    let show_trusted = show_trusted && layer == Layer::Project;
    if digest == "missing" || (trust == TrustState::Trusted && !show_trusted) {
        return None;
    }
    // The web's wording.
    let (subject, lower, effect, sentence) = match layer {
        Layer::User => (
            "Your agent settings file",
            "your agent settings file",
            "the last version you trusted stays in effect, and User controls show it, read-only",
            "The last version you trusted stays in effect, and User controls show it, read-only",
        ),
        Layer::Project => (
            "This project's settings file",
            "this project's settings file",
            "the project uses your settings and its column is locked",
            "The project uses your settings and its column is locked",
        ),
    };
    let review = state.review(layer).map(|review| review.read(cx));
    let problem = review.and_then(|r| r.notice().or(r.error()).map(str::to_string));
    let changed = review.is_some_and(|r| r.changed_since_decision());
    let busy = review.is_some_and(|r| r.busy());
    let (tone, title, text) = match trust {
        TrustState::NeedsReview => (
            Tone::Warning,
            format!("{subject} is waiting for your review"),
            Some(problem.unwrap_or_else(|| {
                let changed = if changed {
                    "Changed outside Nerve's settings. "
                } else {
                    ""
                };
                format!("{changed}Until you trust it, {effect}.")
            })),
        ),
        TrustState::Declined => (
            Tone::Neutral,
            format!("You declined {lower}"),
            Some(problem.unwrap_or_else(|| {
                let changed = if changed { "It changed since. " } else { "" };
                format!("{changed}{sentence}.")
            })),
        ),
        TrustState::Trusted => (
            Tone::Neutral,
            problem.unwrap_or_else(|| {
                format!("{subject} is trusted. Edits you make in Nerve keep it trusted.")
            }),
            None,
        ),
    };
    let (open, decline) = (documents.clone(), documents.clone());
    let revoke = documents.clone();
    let actions = TrustDecisionActions::new(name("agent-trust"), trust)
        .busy(busy)
        .on_trust(move |_, cx| open.update(cx, |s, cx| s.open_review(layer, cx)))
        .on_decline(move |_, cx| decline.update(cx, |s, cx| s.decline(layer, cx)))
        .on_revoke(move |_, cx| revoke.update(cx, |s, cx| s.decline(layer, cx)));
    let mut callout = Callout::new(name("agent-notice"), tone, title).icon(IconName::ShieldCheck);
    if let Some(text) = text {
        callout = callout.text(text);
    }
    Some(callout.action(actions).into_any_element())
}
