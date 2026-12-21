//! Small pieces the previews share.

use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, Styled, Window, div};
use nerve_ui::prelude::*;
use nerve_ui::{ActiveTheme, IconSize, Spinner, TextRole, v_flex};

use super::chrome::ChromeSlot;

/// The element of a host slot, if it set one.
pub fn slot(slot: &Option<ChromeSlot>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    slot.as_ref().map(|build| build(window, cx))
}

/// A centred message over a preview that has nothing to show (undecodable
/// bytes, a diagram that never rendered). Not chrome: it is the content.
pub fn message(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    cx: &App,
) -> impl IntoElement {
    let c = &cx.theme().colors;
    v_flex()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .gap_1()
        .p_6()
        .text_role(TextRole::Ui)
        .child(div().text_color(c.text.default).child(title.into()))
        .child(div().text_color(c.text.muted).child(detail.into()))
}

/// A spinner centred over a preview that is still loading.
pub fn busy(cx: &App) -> impl IntoElement {
    let _ = cx;
    v_flex()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .child(Spinner::new().size(IconSize::Medium))
}
