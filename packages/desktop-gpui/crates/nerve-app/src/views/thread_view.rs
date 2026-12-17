//! The transcript of the open conversation, virtualized and following the tail.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, FollowMode, InteractiveElement, IntoElement, ListAlignment,
    ListState, ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription,
    Window, div, list, prelude::FluentBuilder, px, rems,
};
use nerve_ui::prelude::*;
use nerve_ui::style::{CONTENT_INSET, radius};

use crate::markdown;
use crate::store::Thread;
use crate::transcript::{Item, ToolStatus};

pub struct ThreadView {
    thread: Entity<Thread>,
    items: Rc<Vec<Item>>,
    list_state: ListState,
    _observe: Subscription,
}

impl ThreadView {
    pub fn new(thread: Entity<Thread>, cx: &mut Context<Self>) -> Self {
        let list_state = ListState::new(0, ListAlignment::Top, px(1000.));
        list_state.set_follow_mode(FollowMode::Tail);
        let observe = cx.observe(&thread, |this, _, cx| this.sync(cx));
        let mut view = Self {
            thread,
            items: Rc::new(Vec::new()),
            list_state,
            _observe: observe,
        };
        view.sync(cx);
        view
    }

    /// Recomputes items and re-measures only what changed (usually the tail).
    fn sync(&mut self, cx: &mut Context<Self>) {
        let next = self.thread.read(cx).transcript.items();
        let previous = &self.items;
        let first_change = previous
            .iter()
            .zip(next.iter())
            .position(|(a, b)| a != b)
            .unwrap_or(previous.len().min(next.len()));
        if first_change < previous.len() || next.len() != previous.len() {
            self.list_state
                .splice(first_change..previous.len(), next.len() - first_change);
        }
        self.items = Rc::new(next);
        cx.notify();
    }
}

impl Render for ThreadView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let thread = self.thread.read(cx);
        if let Some(error) = &thread.error {
            return centered(
                Label::new(format!("Could not load the conversation: {error}"))
                    .color(Tone::Destructive),
            )
            .into_any_element();
        }
        if !thread.loaded {
            return centered(Spinner::new().size(IconSize::Large)).into_any_element();
        }
        let items = self.items.clone();
        div()
            .id("transcript")
            .role(Role::Log)
            .aria_label("Transcript")
            .size_full()
            .child(
                list(self.list_state.clone(), move |ix, _window, cx| {
                    render_item(&items[ix], ix, cx)
                })
                .size_full(),
            )
            .into_any_element()
    }
}

fn centered(child: impl IntoElement) -> gpui::Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(child)
}

fn column(child: impl IntoElement) -> gpui::Div {
    div().w_full().px(CONTENT_INSET).child(child)
}

fn render_item(item: &Item, ix: usize, cx: &mut App) -> AnyElement {
    let c = cx.theme().colors.clone();
    let top = if ix == 0 { rems(1.) } else { rems(0.25) };
    let body = match item {
        Item::User { text } => div()
            .flex()
            .justify_end()
            .pt_2()
            .child(
                div()
                    .max_w(gpui::relative(0.75))
                    .px_2p5()
                    .py_1p5()
                    .rounded(radius::LG)
                    .bg(c.element.background)
                    .text_role(TextRole::Body)
                    .text_color(c.text.default)
                    .child(text.clone()),
            )
            .into_any_element(),
        Item::Text { text, .. } => markdown::render(text, cx),
        Item::Thinking { text, streaming } => h_flex()
            .items_start()
            .gap_2()
            .text_role(TextRole::Ui)
            .text_color(c.text.muted)
            .child(div().pt_0p5().child(if *streaming {
                Spinner::new().into_any_element()
            } else {
                Icon::new(IconName::Lightbulb)
                    .size(IconSize::Small)
                    .into_any_element()
            }))
            .child(div().flex_1().min_w_0().line_clamp(4).child(text.clone()))
            .into_any_element(),
        Item::Tool {
            name,
            summary,
            status,
        } => {
            let pending = matches!(
                status,
                ToolStatus::AwaitingApproval | ToolStatus::AwaitingInput
            );
            let warning = cx.theme().colors.warning;
            h_flex()
                .gap_2()
                .h(rems(1.625))
                .pl_2()
                .pr_1()
                .rounded(radius::LG)
                .border_1()
                .border_color(if pending {
                    warning.border
                } else {
                    c.border.default
                })
                .when(pending, |el| el.bg(warning.background))
                .text_role(TextRole::Ui)
                .child(tool_glyph(*status))
                .child(
                    div()
                        .flex_none()
                        .text_color(c.text.default)
                        .child(name.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_role(TextRole::Code)
                        .text_color(c.text.muted)
                        .child(summary.clone()),
                )
                .when(*status == ToolStatus::AwaitingApproval, |el| {
                    el.child(Badge::new("Needs approval").tone(Tone::Warning))
                })
                .when(*status == ToolStatus::AwaitingInput, |el| {
                    el.child(Badge::new("Needs input").tone(Tone::Warning))
                })
                .into_any_element()
        }
        Item::Notice { text, error } => {
            let tone = cx.theme().status(if *error {
                Tone::Destructive
            } else {
                Tone::Neutral
            });
            h_flex()
                .items_start()
                .gap_2()
                .px_2p5()
                .py_1p5()
                .rounded(radius::LG)
                .border_1()
                .border_color(if *error {
                    tone.border
                } else {
                    c.border.variant
                })
                .bg(tone.background)
                .text_role(TextRole::Ui)
                .text_color(if *error { tone.fg } else { c.text.muted })
                .child(
                    Icon::new(if *error {
                        IconName::CircleAlert
                    } else {
                        IconName::FileText
                    })
                    .size(IconSize::Small)
                    .color(tone.fg),
                )
                .child(div().flex_1().min_w_0().child(text.clone()))
                .into_any_element()
        }
    };
    column(body).pt(top).pb(rems(0.25)).into_any_element()
}

fn tool_glyph(status: ToolStatus) -> AnyElement {
    let icon = |name, color: TextColor| {
        Icon::new(name)
            .size(IconSize::Small)
            .color(color)
            .into_any_element()
    };
    match status {
        ToolStatus::Drafting | ToolStatus::Pending | ToolStatus::Running => {
            Spinner::new().color(Tone::Info).into_any_element()
        }
        ToolStatus::AwaitingApproval => icon(IconName::Shield, Tone::Warning.into()),
        ToolStatus::AwaitingInput => icon(IconName::Bell, Tone::Warning.into()),
        ToolStatus::Completed => icon(IconName::Check, Tone::Success.into()),
        ToolStatus::Failed => icon(IconName::X, Tone::Destructive.into()),
        ToolStatus::Denied | ToolStatus::Cancelled => icon(IconName::X, TextColor::Muted),
    }
}
