//! The pages only the phone layout has. The rest of what it shows are the
//! desktop's panels and tabs; see `shell/workspace/phone.rs`.

mod inbox;
mod projects;
mod settings;

use gpui::{
    AnyElement, App, Div, InteractiveElement, ParentElement, SharedString, Stateful, div,
    prelude::*,
};
use nerve_client::contracts::ConversationSummary;
use nerve_ui::phone::TOUCH_TARGET;
use nerve_ui::prelude::*;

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

/// A row as wide as the page. The caller adds what it does.
pub fn row(id: impl Into<SharedString>, name: SharedString, cx: &App) -> Stateful<Div> {
    let pressed = cx.theme().colors.ghost.active;
    div()
        .id(id.into())
        .role(gpui::Role::Button)
        .aria_label(name)
        .flex_none()
        .w_full()
        .min_h(TOUCH_TARGET)
        .px_4()
        .py_2()
        .cursor_pointer()
        .active(move |s| s.bg(pressed))
}

/// A [`row`] with an icon and a line of detail that leads to another page.
pub fn nav_row(
    id: impl Into<SharedString>,
    leading: AnyElement,
    title: SharedString,
    detail: Option<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    row(id, title.clone(), cx).child(
        h_flex()
            .w_full()
            .gap_3()
            .child(leading)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(Label::new(title).truncate())
                    .when_some(detail, |el, detail| {
                        el.child(
                            Label::new(detail)
                                .role(TextRole::Caption)
                                .color(TextColor::Muted)
                                .truncate(),
                        )
                    }),
            )
            .child(
                Icon::new(IconName::ChevronRight)
                    .size(IconSize::Small)
                    .color(TextColor::Muted),
            ),
    )
}

fn section(label: &'static str, count: Option<usize>) -> AnyElement {
    div()
        .px_4()
        .pt_4()
        .pb_1()
        .child(
            GroupLabel::new(label)
                .flush()
                .when_some(count, |label, count| label.count(count)),
        )
        .into_any_element()
}
