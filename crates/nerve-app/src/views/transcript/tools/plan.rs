//! plan_present (`PlanPresentToolView.svelte`): the card shows the plan's
//! first lines, its review status and the review actions, Accept & Implement
//! and Reject Plan. "Open plan" shows the whole plan as Markdown in a sheet
//! with the same actions (the web shows it in the details view).
//!
//! The review state (a decision in flight, the last error) is shared by the
//! card and the sheet through [`PlanReviews`], keyed by tool call id.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext, Context, ElementId, Entity, EntityId, FocusHandle, Focusable,
    Global, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::super::select::slots;
use super::approval::submit;
use super::card::{CardAction, Chip, error_section, section};
use super::chip_tone;
use super::interactive::Waiting;
use super::plan_model::{self, Chosen};
use super::presentation::COLLAPSED_LINES;
use super::presentation::interactive::{
    PlanConfirmation, PlanReview, PlanStatus, plan_accept_resolution, plan_preview, plan_review,
    plan_summary,
};
use super::presentation::paths::basename;
use crate::hub::InteractionOutcome;
use crate::markdown::MarkdownDoc;
use crate::transcript::rows::{ToolRow, ToolStatus};

/// What the card shows for a plan_present call.
pub(super) struct PlanParts {
    pub sections: Vec<AnyElement>,
    /// The status chip replaces the lifecycle chips, as on the web.
    pub chips: Vec<Chip>,
    pub actions: Vec<CardAction>,
    pub buttons: Option<AnyElement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
    Accepting,
    Rejecting,
}

#[derive(Default)]
struct ReviewState {
    busy: Option<Busy>,
    error: Option<String>,
    /// Views to re-render when the state changes (transcript, sheet).
    views: Vec<EntityId>,
}

/// Review state per tool call id.
#[derive(Default)]
struct PlanReviews(HashMap<String, Entity<ReviewState>>);

impl Global for PlanReviews {}

fn review_state(tool_call_id: &str, view: EntityId, cx: &mut App) -> Entity<ReviewState> {
    let state = cx
        .default_global::<PlanReviews>()
        .0
        .get(tool_call_id)
        .cloned()
        .unwrap_or_else(|| {
            let state = cx.new(|_| ReviewState::default());
            cx.default_global::<PlanReviews>()
                .0
                .insert(tool_call_id.to_string(), state.clone());
            state
        });
    state.update(cx, |s, _| {
        if !s.views.contains(&view) {
            s.views.push(view);
        }
    });
    state
}

/// Re-renders the card's transcript and an open plan sheet (it observes
/// the state).
fn notify(state: &Entity<ReviewState>, cx: &mut App) {
    for view in state.read(cx).views.clone() {
        cx.notify(view);
    }
    state.update(cx, |_, cx| cx.notify());
}

/// What a review action needs.
#[derive(Clone)]
struct Review {
    tool_call_id: String,
    confirmation: Option<PlanConfirmation>,
    state: Entity<ReviewState>,
}

impl Review {
    fn accept(&self, chosen: Chosen, cx: &mut App, on_done: impl FnOnce(&mut App) + 'static) {
        let Some(confirmation) = &self.confirmation else {
            return;
        };
        if self.state.read(cx).busy.is_some() {
            return;
        }
        let (model, reasoning) = match chosen {
            Some((model, reasoning)) => (Some(model), Some(reasoning.key().to_string())),
            None => (None, None),
        };
        let resolution = plan_accept_resolution(
            confirmation,
            &nerve_client::create_id("input"),
            model,
            reasoning,
        );
        self.run(Busy::Accepting, resolution, cx, on_done);
    }

    fn reject(&self, cx: &mut App, on_done: impl FnOnce(&mut App) + 'static) {
        if self.confirmation.is_none() || self.state.read(cx).busy.is_some() {
            return;
        }
        let resolution = serde_json::json!({ "kind": "plan_review", "decision": "reject" });
        self.run(Busy::Rejecting, resolution, cx, on_done);
    }

    fn run(
        &self,
        busy: Busy,
        resolution: serde_json::Value,
        cx: &mut App,
        on_done: impl FnOnce(&mut App) + 'static,
    ) {
        self.state.update(cx, |s, _| {
            s.busy = Some(busy);
            s.error = None;
        });
        notify(&self.state, cx);
        let state = self.state.clone();
        let view = state.read(cx).views.first().copied();
        let Some(view) = view else { return };
        submit(
            self.tool_call_id.clone(),
            resolution,
            view,
            cx,
            move |result, cx| {
                let fallback = match busy {
                    Busy::Accepting => "Could not accept the plan.",
                    Busy::Rejecting => "Could not reject the plan.",
                };
                let error = match result {
                    Ok(InteractionOutcome::Resolved) => None,
                    Ok(InteractionOutcome::RefreshRequired { reason }) => Some(
                        if reason.as_deref() == Some("requirement_conflict") {
                            "Profile requirements conflict with the chosen model or reasoning. The plan remains open; repair the conflict and confirm again. No implementation request was submitted."
                        } else {
                            "Profile or configuration changed, or a previous approval was interrupted. The plan remains open; review the current configuration and refreshed requirements, then confirm again. No implementation request was submitted."
                        }
                        .to_string(),
                    ),
                    Ok(InteractionOutcome::Unavailable) => Some(
                        "Configuration unavailable; reload it before confirming again. The review remains open and no implementation request was submitted."
                            .to_string(),
                    ),
                    Err(e) if e.trim().is_empty() => Some(fallback.to_string()),
                    Err(e) => Some(e),
                };
                let ok = error.is_none();
                state.update(cx, |s, _| {
                    s.busy = None;
                    s.error = error;
                });
                notify(&state, cx);
                if ok {
                    on_done(cx);
                }
            },
        );
    }
}

struct ReviewButtons {
    accept: AnyElement,
    reject: AnyElement,
}

impl ReviewButtons {
    /// Side by side in the card, the main one first.
    fn row(self) -> AnyElement {
        h_flex()
            .gap_2()
            .child(self.accept)
            .child(self.reject)
            .into_any_element()
    }
}

/// Accept & Implement and Reject Plan: live while the review waits,
/// disabled afterwards with the chosen one checked.
fn review_buttons(
    review: &Review,
    status: PlanStatus,
    prefix: &str,
    on_done: impl Fn(&mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> ReviewButtons {
    let busy = review.state.read(cx).busy;
    let pending = status == PlanStatus::Pending && review.confirmation.is_some();
    let disabled = !pending || busy.is_some();
    let accepted = status == PlanStatus::Accepted;
    let rejected = matches!(status, PlanStatus::ChangesRequested | PlanStatus::Discarded);
    let c = cx.theme().colors.clone();
    let accept_style = if accepted {
        ButtonStyle::Tinted(Tone::Success)
    } else {
        ButtonStyle::Solid
    };
    let accept_fg = if accepted {
        c.success.fg
    } else if disabled {
        c.text.disabled
    } else {
        c.solid.on_accent
    };
    let accept_label = if busy == Some(Busy::Accepting) {
        "Accepting…"
    } else {
        "Accept & Implement"
    };
    let accept = {
        let review = review.clone();
        let done = on_done.clone();
        move |window: &mut Window, cx: &mut App| {
            let done = done.clone();
            let window_handle = window.window_handle();
            review.accept(None, cx, move |cx| {
                window_handle
                    .update(cx, |_, window, cx| done(window, cx))
                    .ok();
            });
        }
    };
    let reject = {
        let review = review.clone();
        let done = on_done.clone();
        move |window: &mut Window, cx: &mut App| {
            let done = done.clone();
            let window_handle = window.window_handle();
            review.reject(cx, move |cx| {
                window_handle
                    .update(cx, |_, window, cx| done(window, cx))
                    .ok();
            });
        }
    };
    let accept_click = accept.clone();
    let choose = {
        let review = review.clone();
        let done = on_done.clone();
        move |window: &mut Window, cx: &mut App| {
            let Some(confirmation) = &review.confirmation else {
                return;
            };
            let target = confirmation.target_profile.clone();
            let (review, done) = (review.clone(), done.clone());
            let window_handle = window.window_handle();
            plan_model::open(
                target,
                move |chosen, cx| {
                    let done = done.clone();
                    review.accept(chosen, cx, move |cx| {
                        window_handle
                            .update(cx, |_, window, cx| done(window, cx))
                            .ok();
                    });
                },
                window,
                cx,
            );
        }
    };
    let menu = vec![
        MenuEntry::item("Accept & implement", accept).disabled(disabled),
        MenuEntry::Separator,
        MenuEntry::item("Choose model & implement", choose).disabled(disabled),
    ];
    let reject_fg = if disabled && !rejected {
        c.text.disabled
    } else {
        c.text.default
    };
    ReviewButtons {
        accept: SplitButton::new(
            ElementId::Name(format!("{prefix}:accept").into()),
            "Accept & Implement",
            "Accept options",
        )
        .style(accept_style)
        // The chosen action keeps its tint (the web's aria-disabled
        // look); a disabled button would fade it to grey.
        .disabled(disabled && !accepted)
        .when(!accepted, |el| {
            el.on_click(move |_, window, cx| accept_click(window, cx))
                .menu(menu)
        })
        .when(accepted, |el| {
            el.child(
                Icon::new(IconName::Check)
                    .size(IconSize::Small)
                    .color(accept_fg),
            )
        })
        .when(busy == Some(Busy::Accepting), |el| {
            el.child(Spinner::new().size(IconSize::Small).color(accept_fg))
        })
        .child(div().child(accept_label))
        .into_any_element(),
        reject: ButtonLike::new(
            ElementId::Name(format!("{prefix}:reject").into()),
            "Reject Plan",
        )
        .style(ButtonStyle::Outlined)
        .disabled(disabled && !rejected)
        .when(!rejected, |el| {
            el.on_click(move |_, window, cx| reject(window, cx))
        })
        .when(rejected, |el| {
            el.child(
                Icon::new(IconName::Check)
                    .size(IconSize::Small)
                    .color(reject_fg),
            )
        })
        .when(busy == Some(Busy::Rejecting), |el| {
            el.child(Spinner::new().size(IconSize::Small).color(reject_fg))
        })
        .child(div().child(if busy == Some(Busy::Rejecting) {
            "Rejecting…"
        } else {
            "Reject Plan"
        }))
        .into_any_element(),
    }
}

fn status_chip(status: PlanStatus) -> Vec<Chip> {
    status
        .chip()
        .map(|chip| Chip::new(chip.text).tone(chip_tone(chip.tone)))
        .into_iter()
        .collect()
}

/// The plan card, or `None` when the call carries no review yet.
pub(super) fn render(row: &ToolRow, id: &str, view: EntityId, cx: &mut App) -> Option<PlanParts> {
    let Some(review) = plan_review(row) else {
        // A failed call or one not yet presented: its summary, muted.
        let summary = plan_summary(row).filter(|_| row.status.is_settled())?;
        return Some(PlanParts {
            sections: vec![
                section()
                    .text_role(TextRole::Ui)
                    .text_color(cx.theme().colors.text.muted)
                    .child(summary)
                    .into_any_element(),
            ],
            chips: Vec::new(),
            actions: Vec::new(),
            buttons: None,
        });
    };
    let tool_call_id = row.record_id.clone()?;
    let state = review_state(&tool_call_id, view, cx);
    if row.status.is_settled() {
        state.update(cx, |s, _| s.busy = None);
    }
    let error = state.read(cx).error.clone();
    let handle = Review {
        tool_call_id: tool_call_id.clone(),
        confirmation: review.confirmation.clone(),
        state,
    };
    let mut sections = Vec::new();
    let preview = plan_preview(review.content.trim_end(), COLLAPSED_LINES);
    if !preview.trim().is_empty() {
        sections.push(
            section()
                .font_mono()
                .text_role(TextRole::Ui)
                .text_color(cx.theme().colors.text.default)
                .child(slots::text(preview, cx))
                .into_any_element(),
        );
    }
    if let Some(error) = error {
        sections.push(error_section(error, cx));
    }
    let open = {
        let review = review.clone();
        let handle = handle.clone();
        move |window: &mut Window, cx: &mut App| {
            PlanSheet::open(review.clone(), handle.clone(), window, cx)
        }
    };
    let actions = (!review.content.trim().is_empty())
        .then(|| CardAction::new("Open plan", "Open the plan", open))
        .into_iter()
        .collect();
    Some(PlanParts {
        sections,
        chips: status_chip(review.status),
        actions,
        buttons: Some(
            review_buttons(&handle, review.status, &format!("plan:{id}"), |_, _| {}, cx).row(),
        ),
    })
}

/// A plan that waits for its review: a way to read it, and the decision.
pub(super) fn panel(row: &ToolRow, id: &str, view: EntityId, cx: &mut App) -> Option<Waiting> {
    let review = plan_review(row).filter(|review| review.confirmation.is_some())?;
    let tool_call_id = row.record_id.clone()?;
    let state = review_state(&tool_call_id, view, cx);
    let error = state.read(cx).error.clone();
    let handle = Review {
        tool_call_id,
        confirmation: review.confirmation.clone(),
        state,
    };
    let c = cx.theme().colors.clone();
    let title = review.name();
    let actions =
        review_buttons(&handle, review.status, &format!("plan:{id}"), |_, _| {}, cx).row();
    let open = h_flex()
        .id(ElementId::Name(format!("plan-open:{id}").into()))
        .role(gpui::Role::Button)
        .aria_label("Open the plan")
        .tab_index(0)
        .mx_3()
        .my_2()
        .px_3()
        .min_h(rems(3.25))
        .gap_2()
        .rounded(radius::MD)
        .border_1()
        .border_color(c.border.default)
        .bg(c.surface.editor)
        .cursor_pointer()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(Label::new(title).truncate())
                .child(
                    Label::new("Read before accepting")
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                ),
        )
        .child(Icon::new(IconName::ChevronRight).size(IconSize::Small))
        .on_click(move |_, window, cx| PlanSheet::open(review.clone(), handle.clone(), window, cx))
        .into_any_element();
    let mut sections = vec![open];
    sections.extend(error.map(|error| error_section(error, cx)));
    Some(Waiting {
        icon: IconName::ListChecks,
        title: "Plan ready".into(),
        part: 0,
        sections,
        actions,
    })
}

impl PlanReview {
    /// Its title, or its file's name.
    fn name(&self) -> SharedString {
        self.title
            .clone()
            .or_else(|| self.path.as_deref().map(|p| basename(p).to_string()))
            .unwrap_or_else(|| "Plan".into())
            .into()
    }
}

/// The whole plan as Markdown with the review actions.
struct PlanSheet {
    focus: FocusHandle,
    review: PlanReview,
    handle: Review,
    doc: MarkdownDoc,
    _observe: Subscription,
}

impl PlanSheet {
    fn open(review: PlanReview, handle: Review, window: &mut Window, cx: &mut App) {
        let sheet = cx.new(|cx: &mut Context<Self>| {
            let observe = cx.observe(&handle.state, |_, _, cx| cx.notify());
            Self {
                focus: cx.focus_handle(),
                doc: MarkdownDoc::new(&review.content, false),
                review,
                handle,
                _observe: observe,
            }
        });
        ModalLayer::open(sheet, ModalOptions::default(), window, cx);
    }
}

impl Focusable for PlanSheet {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PlanSheet {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let title = self.review.name();
        let status = if self.handle.confirmation.is_some() {
            PlanStatus::Pending
        } else {
            self.review.status
        };
        let error = self.handle.state.read(cx).error.clone();
        let chip = status.chip();
        let ReviewButtons { accept, reject } =
            review_buttons(&self.handle, status, "plan-sheet", ModalLayer::close, cx);
        DialogShell::new("plan-sheet", &self.focus, title)
            .size(DialogSize::Wide)
            .when_some(self.review.path.clone(), |d, path| d.context(path))
            .when_some(chip, |d, chip| {
                d.title_adornment(Badge::new(chip.text).tone(chip_tone(chip.tone)))
            })
            .child(
                div()
                    .text_role(TextRole::Body)
                    .text_color(c.text.default)
                    .child(self.doc.render(cx)),
            )
            .when_some(error, |d, error| {
                d.child(
                    div()
                        .px_2()
                        .py_1p5()
                        .rounded(radius::MD)
                        .bg(c.destructive.background)
                        .text_color(c.destructive.fg)
                        .child(error),
                )
            })
            .footer(
                Button::new("plan-sheet-close", "Close")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(reject)
            .footer(accept)
    }
}

/// Whether a row is a plan review the card renders itself.
pub(super) fn owns(row: &ToolRow) -> bool {
    row.name == "plan_present" && row.status != ToolStatus::Drafting
}
