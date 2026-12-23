//! One reviewed item on its own page (the web's `ConfigurationReviewCallout`
//! and `ConfigurationReviewSections`): the decision, then what it can do and
//! the files the decision covers.

use std::rc::Rc;

use gpui::{AnyElement, App, Entity, IntoElement, ParentElement, Styled, Window, div};
use nerve_client::contracts::TrustState;
use nerve_ui::components::{Callout, SettingsSection};
use nerve_ui::prelude::*;

use crate::settings::item_review::ItemReview;
use crate::trust::TrustDecisionActions;
use crate::views::review::{OpenSource, capability_list, source_list};

fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The decision notice of an item's own page. `effect` is what not trusting
/// it means, as a clause ("the agent is not told about it"). `None` until the
/// review is read.
pub fn item_review_callout(
    review: &Entity<ItemReview>,
    effect: &str,
    cx: &App,
) -> Option<AnyElement> {
    let item = review.read(cx);
    let detail = item.detail()?;
    let problem = item.notice().or(item.error()).map(str::to_string);
    let changed = detail.changed_since_decision;
    let (tone, title, text) = match detail.state {
        TrustState::NeedsReview => {
            let changed = if changed {
                "Changed outside Nerve's settings. "
            } else {
                ""
            };
            (
                Tone::Warning,
                "Waiting for your review".to_string(),
                Some(problem.unwrap_or_else(|| format!("{changed}Until you trust it, {effect}."))),
            )
        }
        TrustState::Declined => {
            let changed = if changed { "It changed since. " } else { "" };
            (
                Tone::Neutral,
                "You declined it".to_string(),
                Some(problem.unwrap_or_else(|| format!("{changed}{}.", sentence(effect)))),
            )
        }
        TrustState::Trusted => (
            Tone::Neutral,
            problem
                .unwrap_or_else(|| "Trusted. Edits you make in Nerve keep it trusted.".to_string()),
            None,
        ),
    };
    let (trust, decline, revoke) = (review.clone(), review.clone(), review.clone());
    let actions = TrustDecisionActions::new("item-trust", detail.state)
        .busy(item.busy())
        .on_trust(move |_, cx| trust.update(cx, |s, cx| s.trust(cx)))
        .on_decline(move |_, cx| decline.update(cx, |s, cx| s.decline(cx)))
        .on_revoke(move |_, cx| revoke.update(cx, |s, cx| s.decline(cx)));
    let mut callout = Callout::new("item-review", tone, title).icon(IconName::ShieldCheck);
    if let Some(text) = text {
        callout = callout.text(text);
    }
    Some(callout.action(actions).into_any_element())
}

/// The decision notice of a whole file or item on a list (the web's
/// `ConfigurationReviewCallout` with a `subject`): "This project's permission
/// rules file is waiting for your review". `error` replaces the explanation.
/// The caller adds the actions; `None` when a trusted file is not shown.
#[expect(clippy::too_many_arguments, reason = "each is one part of the notice")]
pub fn file_review_callout(
    id: &'static str,
    state: TrustState,
    subject: &str,
    effect: &str,
    changed: bool,
    error: Option<String>,
    show_trusted: bool,
    actions: TrustDecisionActions,
) -> Option<AnyElement> {
    let (tone, title, text) = match state {
        TrustState::NeedsReview => {
            let changed = if changed {
                "Changed outside Nerve's settings. "
            } else {
                ""
            };
            (
                Tone::Warning,
                format!("{subject} is waiting for your review"),
                Some(error.unwrap_or_else(|| format!("{changed}Until you trust it, {effect}."))),
            )
        }
        TrustState::Declined => {
            let changed = if changed { "It changed since. " } else { "" };
            (
                Tone::Neutral,
                format!("You declined {}", lowercase_first(subject)),
                Some(error.unwrap_or_else(|| format!("{changed}{}.", sentence(effect)))),
            )
        }
        TrustState::Trusted if show_trusted => (
            Tone::Neutral,
            error.unwrap_or_else(|| {
                format!("{subject} is trusted. Edits you make in Nerve keep it trusted.")
            }),
            None,
        ),
        TrustState::Trusted => return None,
    };
    let mut callout = Callout::new(id, tone, title).icon(IconName::ShieldCheck);
    if let Some(text) = text {
        callout = callout.text(text);
    }
    Some(callout.action(actions).into_any_element())
}

fn lowercase_first(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_lowercase().chain(chars).collect())
        .unwrap_or_default()
}

/// "What it can do" and "Source", each a section; empty until read.
pub fn item_review_sections(
    review: &Entity<ItemReview>,
    window: &mut Window,
    cx: &mut App,
) -> Vec<(&'static str, AnyElement)> {
    let item = review.read(cx);
    let Some(detail) = item.detail().cloned() else {
        return Vec::new();
    };
    let all = item.all_sources();
    let highlight = detail.state != TrustState::Trusted;
    let open = item.source_project(cx).map(|project| -> OpenSource {
        let hub = item.hub().clone();
        Rc::new(move |path: String, window: &mut Window, cx: &mut App| {
            let (hub, project) = (hub.clone(), project.clone());
            window.defer(cx, move |_, cx| {
                hub.update(cx, |hub, cx| {
                    if hub.selected_project(cx) != Some(project.as_str()) {
                        hub.select_project(project, cx);
                    }
                    hub.open_file(&path, None, cx);
                });
            });
        })
    });
    let description = if highlight {
        "What it changes for agents once you trust it."
    } else {
        "What you trusted. A change outside Nerve asks you again."
    };
    let capabilities = SettingsSection::new("item-capabilities", "What it can do")
        .description(description)
        .row(div().w_full().px_3().py_2().child(capability_list(
            &detail.items,
            highlight,
            window,
            cx,
        )));
    let toggle = review.clone();
    let sources = source_list(
        &detail.sources,
        highlight,
        all,
        open,
        move |_, cx| toggle.update(cx, |s, cx| s.toggle_sources(cx)),
        cx,
    );
    let source = SettingsSection::new("item-source", "Source")
        .description("Trust covers exactly these files.")
        .bare()
        .row(sources);
    vec![
        ("capabilities", capabilities.into_any_element()),
        ("source", source.into_any_element()),
    ]
}
