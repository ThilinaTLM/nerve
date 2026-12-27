//! The pages only the phone layout has. The rest of what it shows are the
//! desktop's panels and tabs; see `shell/workspace/phone.rs`.

#[cfg(any(target_family = "wasm", target_os = "android"))]
mod device;
mod inbox;
#[cfg(target_os = "android")]
mod notifications;
mod pages;
mod projects;
#[cfg(target_family = "wasm")]
mod push;
mod settings;

use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement, ParentElement, SharedString, Stateful,
    div, prelude::*,
};
use nerve_client::contracts::ConversationSummary;
use nerve_ui::phone::TOUCH_TARGET;
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

pub use inbox::Inbox;
pub use projects::Projects;
pub use settings::PhoneSettings;

use crate::activity::Indicator;

/// A project's logo in a phone's lists.
pub const LOGO: gpui::Rems = gpui::rems(2.25);

/// Whether the conversation waits for an answer, an approval or a review.
pub fn waits(conv: &ConversationSummary) -> bool {
    Indicator::of(conv) == Indicator::NeedsUser
}

/// The frame of an item in a phone's lists. The caller adds what it does.
pub fn card(id: impl Into<SharedString>, name: SharedString, cx: &App) -> Stateful<Div> {
    let c = &cx.theme().colors;
    let pressed = c.surface.elevated;
    div()
        .id(id.into())
        .role(gpui::Role::Button)
        .aria_label(name)
        .flex_none()
        .w_full()
        .min_h(TOUCH_TARGET)
        .px_3()
        .py_2()
        .rounded(radius::LG)
        .border_1()
        .border_color(c.border.variant)
        .bg(c.surface.card)
        .cursor_pointer()
        .active(move |s| s.bg(pressed))
}

/// Marks a [`card`] that waits for the user.
pub fn waiting_card(card: Stateful<Div>, cx: &App) -> Stateful<Div> {
    let warning = cx.theme().colors.warning;
    card.border_color(warning.border).bg(warning.background)
}

/// A [`card`] with an icon and a line of detail that leads to another page.
pub fn nav_card(
    id: impl Into<SharedString>,
    leading: AnyElement,
    title: SharedString,
    detail: Option<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    card(id, title.clone(), cx)
        .h_flex()
        .gap_3()
        .child(leading)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(Label::new(title).weight(FontWeight::MEDIUM).truncate())
                .children(detail.map(|detail| {
                    Label::new(detail)
                        .role(TextRole::Caption)
                        .color(TextColor::Muted)
                        .truncate()
                })),
        )
}

/// The arrow at the end of a card that opens a page.
fn chevron() -> Icon {
    Icon::new(IconName::ChevronRight)
        .size(IconSize::Small)
        .color(TextColor::Muted)
}

/// A page's scrolling list of [`section`]s and [`card`]s.
fn list(id: &'static str, items: Vec<AnyElement>) -> Stateful<Div> {
    div()
        .id(id)
        .size_full()
        .overflow_y_scroll()
        .child(v_flex().w_full().px_4().gap_1p5().children(items))
}

fn section(label: impl Into<SharedString>, count: Option<usize>) -> AnyElement {
    div()
        .pt_3()
        .child(
            GroupLabel::new(label)
                .flush()
                .when_some(count, |label, count| label.count(count)),
        )
        .into_any_element()
}
