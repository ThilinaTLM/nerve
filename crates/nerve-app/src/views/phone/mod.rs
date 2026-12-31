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
    AnyElement, App, Div, FontWeight, InteractiveElement, ParentElement, Pixels, ScrollHandle,
    SharedString, Stateful, div, prelude::*, px,
};
use nerve_client::contracts::ConversationSummary;
use nerve_ui::phone::TOUCH_TARGET;
use nerve_ui::prelude::*;
use nerve_ui::press::{CardColors, press_card};

pub use inbox::Inbox;
pub use projects::Projects;
pub use settings::PhoneSettings;

use crate::activity::Indicator;

/// A project's logo in a phone's lists.
pub const LOGO: gpui::Rems = gpui::rems(2.25);

const CARD_RADIUS: Pixels = px(8.);

/// What a list leaves free at its end for the New button.
const NEW_BUTTON: Pixels = px(84.);

/// Whether the conversation waits for an answer, an approval or a review.
pub fn waits(conv: &ConversationSummary) -> bool {
    Indicator::of(conv) == Indicator::NeedsUser
}

/// Why a [`card`] is there.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CardKind {
    Plain,
    /// Something in it waits for the user.
    Waiting,
}

impl CardKind {
    pub fn waiting(waiting: bool) -> Self {
        if waiting { Self::Waiting } else { Self::Plain }
    }
}

/// The frame of an item in a phone's lists. The caller adds what it does.
pub fn card(
    id: impl Into<SharedString>,
    name: SharedString,
    kind: CardKind,
    cx: &App,
) -> Stateful<Div> {
    let c = &cx.theme().colors;
    let colors = match kind {
        CardKind::Plain => CardColors {
            background: c.surface.card,
            border: c.border.variant,
        },
        CardKind::Waiting => CardColors {
            background: c.surface.editor.blend(c.warning.background),
            border: c.warning.border,
        },
    };
    div()
        .id(id.into())
        .role(gpui::Role::Button)
        .aria_label(name)
        .relative()
        .flex_none()
        .w_full()
        .min_h(TOUCH_TARGET)
        .px_3()
        .py_2()
        .cursor_pointer()
        .child(press_card(colors, CARD_RADIUS))
}

/// A [`card`] with an icon and a line of detail that leads to another page.
pub fn nav_card(
    id: impl Into<SharedString>,
    leading: AnyElement,
    title: SharedString,
    detail: Option<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    nav_card_of(CardKind::Plain, id, leading, title, detail, cx)
}

fn nav_card_of(
    kind: CardKind,
    id: impl Into<SharedString>,
    leading: AnyElement,
    title: SharedString,
    detail: Option<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    card(id, title.clone(), kind, cx)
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

/// A page's scrolling list of [`section`]s and [`card`]s, with `end` free
/// below the last one.
fn list(
    id: &'static str,
    scroll: &ScrollHandle,
    items: Vec<AnyElement>,
    end: Pixels,
) -> impl IntoElement {
    RubberBand::new(
        SharedString::from(format!("{id}-band")),
        scroll,
        div()
            .id(id)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .child(v_flex().w_full().px_4().pb(end).gap_1p5().children(items)),
    )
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
