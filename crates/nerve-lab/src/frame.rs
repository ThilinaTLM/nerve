//! A stand-in for the app around a mock: static shapes in the app's surfaces
//! and metrics, so a panel can be judged in its place. Not the real views.

use gpui::prelude::*;
use gpui::{AnyElement, AnyView, App, Div, FontWeight, div, rems};
use nerve_ui::prelude::*;
use nerve_ui::style::{CONTENT_INSET, STATUS_BAR_HEIGHT, TAB_BAR_HEIGHT, TITLE_BAR_HEIGHT, radius};

use crate::Slot;

/// Default dock widths in rem, as in `nerve-app/src/shell/dock.rs`.
pub fn dock_width(slot: Slot) -> f32 {
    match slot {
        Slot::LeftDock => 17.5,
        Slot::RightDock | Slot::Centre => 20.,
    }
}

/// The narrowest a dock can be dragged, from the same file.
pub fn narrow_width(slot: Slot) -> f32 {
    match slot {
        Slot::LeftDock => 12.5,
        Slot::RightDock | Slot::Centre => 14.,
    }
}

pub fn desktop(title: &'static str, slot: Slot, view: AnyView, cx: &App) -> AnyElement {
    let c = &cx.theme().colors;
    let mut view = Some(view);
    let mut place = |at: Slot| (at == slot).then(|| view.take()).flatten();
    let left = place(Slot::LeftDock);
    let centre = place(Slot::Centre);
    let right = place(Slot::RightDock);
    v_flex()
        .size_full()
        .bg(c.surface.chrome)
        .child(
            h_flex()
                .flex_none()
                .h(TITLE_BAR_HEIGHT)
                .px_3()
                .gap_3()
                .border_b_1()
                .border_color(c.border.default)
                .child(Icon::new(IconName::NerveMark).color(TextColor::Accent))
                .child(Label::new("nerve").weight(FontWeight::MEDIUM))
                .child(muted("storefront"))
                .child(muted("infra")),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(dock(Slot::LeftDock, cx).border_r_1().child(match left {
                    Some(view) => filled(title, view, cx),
                    None => conversations(cx),
                }))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .bg(c.surface.editor)
                        .child(match centre {
                            Some(view) => filled(title, view, cx),
                            None => conversation(cx),
                        }),
                )
                .child(dock(Slot::RightDock, cx).border_l_1().child(match right {
                    Some(view) => filled(title, view, cx),
                    None => files(cx),
                })),
        )
        .child(
            h_flex()
                .flex_none()
                .h(STATUS_BAR_HEIGHT)
                .px_3()
                .gap_2()
                .border_t_1()
                .border_color(c.border.default)
                .child(Icon::new(IconName::GitBranch).size(IconSize::XSmall))
                .child(muted("main")),
        )
        .into_any_element()
}

/// A phone page: a header with a way back over the mock.
pub fn phone(title: &'static str, view: AnyView, cx: &App) -> AnyElement {
    let c = &cx.theme().colors;
    v_flex()
        .size_full()
        .bg(c.surface.chrome)
        .child(
            h_flex()
                .flex_none()
                .h(rems(3.))
                .px_3()
                .gap_3()
                .border_b_1()
                .border_color(c.border.default)
                .child(Icon::new(IconName::ChevronLeft))
                .child(
                    Label::new(title)
                        .role(TextRole::Heading)
                        .weight(FontWeight::MEDIUM),
                ),
        )
        .child(div().flex_1().min_h_0().child(view))
        .into_any_element()
}

fn dock(slot: Slot, cx: &App) -> Div {
    v_flex()
        .flex_none()
        .h_full()
        .w(rems(dock_width(slot)))
        .border_color(cx.theme().colors.border.default)
}

/// The tab rail and, under it, the mock.
fn filled(title: &'static str, view: AnyView, cx: &App) -> AnyElement {
    v_flex()
        .size_full()
        .child(rail(title, cx))
        .child(div().flex_1().min_h_0().child(view))
        .into_any_element()
}

fn rail(title: &'static str, cx: &App) -> Div {
    let c = &cx.theme().colors;
    h_flex()
        .flex_none()
        .h(TAB_BAR_HEIGHT)
        .items_stretch()
        .bg(c.surface.chrome_track)
        .child(
            h_flex()
                .px_3()
                .bg(c.surface.chrome)
                .border_r_1()
                .border_color(c.border.default)
                .child(Label::new(title)),
        )
        .child(div().flex_1().border_b_1().border_color(c.border.default))
}

fn conversations(cx: &App) -> AnyElement {
    let rows = [
        ("Fix flaky checkout test", "2m"),
        ("Plan the billing migration", "1h"),
        ("Review the search index", "3h"),
        ("Upgrade the image pipeline", "1d"),
    ];
    list("Conversations", rows, cx)
}

fn files(cx: &App) -> AnyElement {
    let rows = [
        ("src/checkout.rs", "+42"),
        ("src/cart/totals.rs", "+8"),
        ("tests/checkout.rs", "+61"),
    ];
    list("Changes", rows, cx)
}

fn list<const N: usize>(
    title: &'static str,
    rows: [(&'static str, &'static str); N],
    cx: &App,
) -> AnyElement {
    v_flex()
        .size_full()
        .child(rail(title, cx))
        .child(v_flex().p_2().children(rows.map(|(name, meta)| {
            h_flex()
                .h(rems(1.75))
                .px_2()
                .gap_2()
                .child(div().flex_1().min_w_0().child(Label::new(name).truncate()))
                .child(muted(meta))
        })))
        .into_any_element()
}

fn conversation(cx: &App) -> AnyElement {
    let c = &cx.theme().colors;
    let said = |text: &'static str| Label::new(text).role(TextRole::Body);
    v_flex()
        .size_full()
        .child(rail("Fix flaky checkout test", cx))
        .child(
            v_flex()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .px(CONTENT_INSET)
                .py_4()
                .gap_4()
                .child(
                    div()
                        .p_3()
                        .rounded(radius::LG)
                        .bg(c.surface.card)
                        .child(said("The checkout test fails about one run in ten. Find out why.")),
                )
                .child(said(
                    "The test reads the cart total before the discount request finishes, \
                     so it passes only when that request is fast.",
                ))
                .child(said(
                    "I changed the test to wait for the total and ran it 200 times without a failure.",
                )),
        )
        .child(
            v_flex()
                .flex_none()
                .mx(CONTENT_INSET)
                .mb_3()
                .p_3()
                .gap_4()
                .rounded(radius::LG)
                .border_1()
                .border_color(c.border.input)
                .bg(c.surface.card)
                .child(
                    Label::new("Ask for changes")
                        .role(TextRole::Body)
                        .color(TextColor::Placeholder),
                )
                .child(
                    h_flex()
                        .gap_3()
                        .child(muted("Developer"))
                        .child(muted("Supervise")),
                ),
        )
        .into_any_element()
}

fn muted(text: &'static str) -> Label {
    Label::new(text).color(TextColor::Muted)
}
