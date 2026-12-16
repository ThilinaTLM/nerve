//! The transcript of the open conversation, virtualized and following the tail.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, FollowMode, InteractiveElement, IntoElement, ListAlignment,
    ListState, ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription,
    Window, div, list, prelude::FluentBuilder, px,
};
use nerve_ui::style::radius;
use nerve_ui::{ActiveTheme, Icon, IconName, Spinner, StyledExt, TextRole, Tone};

use crate::markdown;
use crate::store::Thread;
use crate::transcript::{Item, ToolStatus};

/// Width of the reading column, like Zed's agent panel.
pub const COLUMN_WIDTH: f32 = 760.;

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

    pub fn thread(&self) -> &Entity<Thread> {
        &self.thread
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
        let c = cx.theme().colors.clone();
        if let Some(error) = &thread.error {
            return centered(
                div()
                    .text_color(c.destructive.base)
                    .child(format!("Could not load the conversation: {error}")),
            )
            .into_any_element();
        }
        if !thread.loaded {
            return centered(Spinner::new().size(px(18.))).into_any_element();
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
    div()
        .w_full()
        .flex()
        .justify_center()
        .px_6()
        .child(div().w_full().max_w(px(COLUMN_WIDTH)).child(child))
}

fn render_item(item: &Item, ix: usize, cx: &mut App) -> AnyElement {
    let c = cx.theme().colors.clone();
    let top = if ix == 0 { px(20.) } else { px(6.) };
    let body = match item {
        Item::User { text } => div()
            .flex()
            .justify_end()
            .pt(px(10.))
            .child(
                div()
                    .max_w(gpui::relative(0.85))
                    .px_3()
                    .py_2()
                    .rounded(radius::XL)
                    .bg(c.selected)
                    .text_role(TextRole::Body)
                    .text_color(c.foreground)
                    .child(text.clone()),
            )
            .into_any_element(),
        Item::Text { text, .. } => markdown::render(text, cx),
        Item::Thinking { text, streaming } => div()
            .flex()
            .gap_2()
            .text_role(TextRole::Ui)
            .text_color(c.muted_foreground)
            .child(div().pt(px(2.)).child(if *streaming {
                Spinner::new().size(px(14.)).into_any_element()
            } else {
                Icon::new(IconName::Brain).size(px(14.)).into_any_element()
            }))
            .child(div().flex_1().min_w_0().line_clamp(4).child(text.clone()))
            .into_any_element(),
        Item::Tool {
            name,
            summary,
            status,
        } => {
            let (tone, icon) = tool_indicator(*status);
            let tone_colors = cx.theme().tone(tone);
            div()
                .flex()
                .items_center()
                .gap_2()
                .h(px(28.))
                .px_2()
                .rounded(radius::LG)
                .border_1()
                .border_color(c.border_subtle)
                .bg(c.card)
                .text_role(TextRole::Ui)
                .child(match icon {
                    Some(icon) => Icon::new(icon)
                        .size(px(14.))
                        .color(tone_colors.base)
                        .into_any_element(),
                    None => Spinner::new().size(px(14.)).into_any_element(),
                })
                .child(
                    div()
                        .flex_none()
                        .font_mono()
                        .text_color(c.foreground)
                        .child(name.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_mono()
                        .text_color(c.muted_foreground)
                        .child(summary.clone()),
                )
                .when(*status == ToolStatus::AwaitingApproval, |el| {
                    el.child(nerve_ui::components::Badge::new("Needs approval").tone(Tone::Warning))
                })
                .when(*status == ToolStatus::AwaitingInput, |el| {
                    el.child(nerve_ui::components::Badge::new("Needs input").tone(Tone::Warning))
                })
                .into_any_element()
        }
        Item::Notice { text, error } => {
            let tone = cx.theme().tone(if *error {
                Tone::Destructive
            } else {
                Tone::Neutral
            });
            div()
                .flex()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(radius::LG)
                .bg(tone.subtle)
                .text_role(TextRole::Ui)
                .text_color(if *error {
                    tone.base
                } else {
                    c.muted_foreground
                })
                .child(
                    Icon::new(if *error {
                        IconName::CircleAlert
                    } else {
                        IconName::FileText
                    })
                    .size(px(14.))
                    .color(tone.base),
                )
                .child(div().flex_1().min_w_0().child(text.clone()))
                .into_any_element()
        }
    };
    column(body).pt(top).pb(px(6.)).into_any_element()
}

fn tool_indicator(status: ToolStatus) -> (Tone, Option<IconName>) {
    match status {
        ToolStatus::Drafting | ToolStatus::Pending | ToolStatus::Running => (Tone::Neutral, None),
        ToolStatus::AwaitingApproval | ToolStatus::AwaitingInput => {
            (Tone::Warning, Some(IconName::CircleAlert))
        }
        ToolStatus::Completed => (Tone::Success, Some(IconName::Check)),
        ToolStatus::Failed => (Tone::Destructive, Some(IconName::X)),
        ToolStatus::Denied | ToolStatus::Cancelled => (Tone::Neutral, Some(IconName::X)),
    }
}
