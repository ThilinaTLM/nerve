//! Approval controls in a tool card's footer (`ApprovalPrompt.svelte`,
//! embedded): Approve, with "Approve once" and the durable grants in its
//! menu when the supervisor suggested a rule, and Deny. Also the
//! configuration-blocked state (`ConfigurationBlockedActions.svelte`):
//! Retry or Cancel. Every decision goes through `interaction.resolve`; the
//! card then follows the call's new state from the stream.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext, ElementId, Entity, EntityId, Global, IntoElement, ParentElement,
    Styled, Window, div,
};
use nerve_client::contracts::{ConfigurationReviewTarget, ToolCallInteraction};
use nerve_ui::prelude::*;
use serde_json::Value;

use super::card::section;
use super::presentation::interactive::{
    ApprovalPrompt, PersistScope, approval_resolution, configuration_block,
};
use crate::hub::{DaemonAccess, InteractionOutcome};
use crate::review::target::blocked_targets;
use crate::transcript::rows::ToolRow;
use crate::views::transcript::menu::MenuHost;

/// Sends `resolution` for `tool_call_id` and hands the outcome to `done`,
/// then re-renders `view`. The task is detached: a decision in flight
/// finishes even if its card scrolls away.
pub(super) fn submit(
    tool_call_id: String,
    resolution: Value,
    view: EntityId,
    cx: &mut App,
    done: impl FnOnce(Result<InteractionOutcome, String>, &mut App) + 'static,
) {
    let Some(access) = cx.try_global::<DaemonAccess>().cloned() else {
        done(Err("Not connected to the daemon.".into()), cx);
        cx.notify(view);
        return;
    };
    let request = access.resolve_interaction(tool_call_id, resolution);
    cx.spawn(async move |cx| {
        let result = request.await;
        cx.update(|cx| {
            done(result, cx);
            cx.notify(view);
        });
    })
    .detach();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decision {
    Approve(Option<PersistScope>),
    Deny,
    Retry,
    Cancel,
}

/// A decision in flight and the last failure, per card.
#[derive(Default)]
struct DecisionState {
    busy: Option<Decision>,
    error: Option<String>,
}

/// Decisions per tool call id: a decision in flight survives the card
/// scrolling out of the list.
#[derive(Default)]
struct Decisions(HashMap<String, Entity<DecisionState>>);

impl Global for Decisions {}

fn decision_state(tool_call_id: &str, cx: &mut App) -> Entity<DecisionState> {
    if let Some(state) = cx.default_global::<Decisions>().0.get(tool_call_id) {
        return state.clone();
    }
    let state = cx.new(|_| DecisionState::default());
    cx.default_global::<Decisions>()
        .0
        .insert(tool_call_id.to_string(), state.clone());
    state
}

/// Forgets the decision state of a call that no longer waits.
fn forget(row: &ToolRow, cx: &mut App) {
    if let Some(id) = &row.record_id
        && let Some(decisions) = cx.try_global::<Decisions>()
        && decisions.0.contains_key(id)
    {
        cx.global_mut::<Decisions>().0.remove(id);
    }
}

fn decide(
    state: &Entity<DecisionState>,
    tool_call_id: String,
    decision: Decision,
    view: EntityId,
    cx: &mut App,
) {
    if state.read(cx).busy.is_some() {
        return;
    }
    let resolution = match decision {
        Decision::Approve(scope) => approval_resolution(true, scope),
        Decision::Deny => approval_resolution(false, None),
        Decision::Retry | Decision::Cancel => serde_json::json!({
            "kind": "configuration_blocked",
            "decision": if decision == Decision::Retry { "retry" } else { "cancel" },
        }),
    };
    state.update(cx, |s, _| {
        s.busy = Some(decision);
        s.error = None;
    });
    cx.notify(view);
    let state = state.downgrade();
    submit(tool_call_id, resolution, view, cx, move |result, cx| {
        state
            .update(cx, |s, _| {
                s.busy = None;
                s.error = match result {
                    Ok(InteractionOutcome::Resolved) => None,
                    Ok(_) if matches!(decision, Decision::Retry) => Some(
                        "Configuration is still blocked. Repair the document and retry.".into(),
                    ),
                    Ok(_) => None,
                    Err(e) if e.trim().is_empty() => Some("Could not resolve the approval.".into()),
                    Err(e) => Some(e),
                };
            })
            .ok();
    });
}

/// A button whose label turns into a spinner and progress text while its
/// decision is in flight; `labels` is (idle, in flight).
fn decision_button(
    id: String,
    (label, busy_label): (&'static str, &'static str),
    icon: IconName,
    style: ButtonStyle,
    busy: bool,
    disabled: bool,
    cx: &App,
) -> ButtonLike {
    let fg = if disabled {
        cx.theme().colors.text.disabled
    } else if style == ButtonStyle::Solid {
        cx.theme().colors.solid.on_accent
    } else {
        cx.theme().colors.text.default
    };
    ButtonLike::new(ElementId::Name(id.into()), label)
        .style(style)
        .disabled(disabled)
        .child(if busy {
            Spinner::new()
                .size(IconSize::Small)
                .color(fg)
                .into_any_element()
        } else {
            Icon::new(icon)
                .size(IconSize::Small)
                .color(fg)
                .into_any_element()
        })
        .child(div().child(if busy { busy_label } else { label }))
}

fn error_line(error: Option<String>, cx: &App) -> Option<AnyElement> {
    error.map(|error| {
        div()
            .text_role(TextRole::Ui)
            .text_color(cx.theme().colors.destructive.fg)
            .child(error)
            .into_any_element()
    })
}

/// Approve / Deny for a call that waits for approval.
fn actions(row: &ToolRow, id: &str, view: EntityId, cx: &mut App) -> Option<AnyElement> {
    let prompt = ApprovalPrompt::of(row)?;
    let tool_call_id = row.record_id.clone()?;
    let state = decision_state(&tool_call_id, cx);
    let (busy, error) = {
        let s = state.read(cx);
        (s.busy, s.error.clone())
    };
    let disabled = busy.is_some();
    let approving = matches!(busy, Some(Decision::Approve(_)));
    let on_decide = |decision: Decision| {
        let state = state.clone();
        let tool_call_id = tool_call_id.clone();
        move |_: &mut Window, cx: &mut App| decide(&state, tool_call_id.clone(), decision, view, cx)
    };
    let approve_face = |cx: &App| {
        let fg = if disabled {
            cx.theme().colors.text.disabled
        } else {
            cx.theme().colors.solid.on_accent
        };
        [
            if approving {
                Spinner::new()
                    .size(IconSize::Small)
                    .color(fg)
                    .into_any_element()
            } else {
                Icon::new(IconName::Check)
                    .size(IconSize::Small)
                    .color(fg)
                    .into_any_element()
            },
            div()
                .child(if approving { "Approving…" } else { "Approve" })
                .into_any_element(),
        ]
    };
    let scopes = prompt.persist_scopes();
    let approve: AnyElement = if scopes.is_empty() {
        let click = on_decide(Decision::Approve(None));
        ButtonLike::new(ElementId::Name(format!("approve:{id}").into()), "Approve")
            .style(ButtonStyle::Solid)
            .disabled(disabled)
            .on_click(move |_, window, cx| click(window, cx))
            .children(approve_face(cx))
            .into_any_element()
    } else {
        // The web names the remembered target in each item's tooltip; menu
        // items have no tooltips here, so a header above them names it once.
        let mut menu = vec![
            MenuEntry::item("Approve once", on_decide(Decision::Approve(None))).disabled(disabled),
            MenuEntry::Separator,
            MenuEntry::Header(format!("Remember {}", prompt.reviewed_target()).into()),
        ];
        for scope in scopes {
            menu.push(
                MenuEntry::item(scope.label(), on_decide(Decision::Approve(Some(*scope))))
                    .disabled(disabled),
            );
        }
        let click = on_decide(Decision::Approve(None));
        SplitButton::new(
            ElementId::Name(format!("approve:{id}").into()),
            "Approve",
            "Approval options",
        )
        .disabled(disabled)
        .on_click(move |_, window, cx| click(window, cx))
        .menu(menu)
        .children(approve_face(cx))
        .into_any_element()
    };
    let deny_click = on_decide(Decision::Deny);
    let deny = decision_button(
        format!("deny:{id}"),
        ("Deny", "Denying…"),
        IconName::X,
        ButtonStyle::Outlined,
        busy == Some(Decision::Deny),
        disabled,
        cx,
    )
    .on_click(move |_, window, cx| deny_click(window, cx));
    Some(
        h_flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(approve)
            .child(deny)
            .children(error_line(error, cx))
            .into_any_element(),
    )
}

/// The items the blocked call waits for that the user can review.
fn review_targets(
    row: &ToolRow,
    conversation_id: &str,
    cx: &App,
) -> Option<Vec<ConfigurationReviewTarget>> {
    let Some(ToolCallInteraction::ConfigurationBlocked {
        request,
        resolution: None,
        ..
    }) = &row.interaction
    else {
        return None;
    };
    let request = serde_json::to_value(request).ok()?;
    let hub = cx.try_global::<MenuHost>()?.hub.read(cx);
    let project = hub
        .summary(conversation_id, cx)
        .map(|s| s.project_id.as_str())
        .or_else(|| hub.selected_project(cx));
    Some(blocked_targets(&request, project)).filter(|targets| !targets.is_empty())
}

fn review_button(
    id: &str,
    targets: Vec<ConfigurationReviewTarget>,
    disabled: bool,
    cx: &App,
) -> ButtonLike {
    decision_button(
        format!("review:{id}"),
        ("Review", "Review"),
        IconName::ShieldCheck,
        ButtonStyle::Solid,
        false,
        disabled,
        cx,
    )
    .on_click(move |_, _, cx| {
        let Some(hub) = cx.try_global::<MenuHost>().map(|h| h.hub.clone()) else {
            return;
        };
        let targets = targets.clone();
        hub.update(cx, |hub, cx| hub.open_review(targets, 0, cx));
    })
}

/// The configuration-blocked sheet and its Retry / Cancel controls.
fn blocked(
    row: &ToolRow,
    id: &str,
    conversation_id: &str,
    view: EntityId,
    cx: &mut App,
) -> Option<Overlay> {
    let diagnostics = configuration_block(row)?;
    let tool_call_id = row.record_id.clone()?;
    let state = decision_state(&tool_call_id, cx);
    let (busy, error) = {
        let s = state.read(cx);
        (s.busy, s.error.clone())
    };
    let needs_review = diagnostics.iter().any(|(code, _)| code == "needs-review");
    let review = review_targets(row, conversation_id, cx);
    let reviewable = review.is_some();
    let c = cx.theme().colors.clone();
    let mut sections = vec![
        section()
            .text_role(TextRole::Ui)
            .text_color(c.warning.fg)
            .child(if needs_review {
                "Configuration blocked · A permission file changed outside Nerve and waits for your review. Review it, then retry or cancel this request."
            } else {
                "Configuration blocked · Repair the configuration, then retry or cancel this request."
            })
            .into_any_element(),
    ];
    if !diagnostics.is_empty() {
        sections.push(
            section()
                .gap_1()
                .text_role(TextRole::Ui)
                .children(diagnostics.into_iter().map(|(code, location)| {
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .child(format!("{code}:"))
                        .child(div().font_mono().child(location))
                }))
                .into_any_element(),
        );
    }
    let on_decide = |decision: Decision| {
        let state = state.clone();
        let tool_call_id = tool_call_id.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            decide(&state, tool_call_id.clone(), decision, view, cx)
        }
    };
    let disabled = busy.is_some();
    let actions = h_flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .children(error_line(error, cx))
        .children(review.map(|targets| review_button(id, targets, disabled, cx)))
        .child(
            decision_button(
                format!("retry:{id}"),
                ("Retry", "Retry"),
                IconName::RotateCcw,
                if reviewable {
                    ButtonStyle::Outlined
                } else {
                    ButtonStyle::Solid
                },
                busy == Some(Decision::Retry),
                disabled,
                cx,
            )
            .on_click(on_decide(Decision::Retry)),
        )
        .child(
            decision_button(
                format!("cancel:{id}"),
                ("Cancel", "Cancel"),
                IconName::X,
                ButtonStyle::Outlined,
                busy == Some(Decision::Cancel),
                disabled,
                cx,
            )
            .on_click(on_decide(Decision::Cancel)),
        )
        .into_any_element();
    Some(Overlay {
        sections: Some(sections),
        actions,
    })
}

/// Why a call needs approval, for the answer panel.
pub(super) fn reason(row: &ToolRow) -> Option<String> {
    ApprovalPrompt::of(row)
        .map(|prompt| prompt.reason)
        .filter(|reason| !reason.trim().is_empty())
}

/// What a waiting call adds to its card.
pub(super) struct Overlay {
    /// Replaces the sheet (a configuration block explains itself).
    pub sections: Option<Vec<AnyElement>>,
    /// The footer's decision controls.
    pub actions: AnyElement,
}

/// The approval or configuration-block controls of a call that waits for
/// one, for any tool's card.
pub(super) fn overlay(
    row: &ToolRow,
    id: &str,
    conversation_id: &str,
    view: EntityId,
    cx: &mut App,
) -> Option<Overlay> {
    if let Some(overlay) = blocked(row, id, conversation_id, view, cx) {
        return Some(overlay);
    }
    match actions(row, id, view, cx) {
        Some(actions) => Some(Overlay {
            sections: None,
            actions,
        }),
        None => {
            if row.status.is_settled() {
                forget(row, cx);
            }
            None
        }
    }
}
