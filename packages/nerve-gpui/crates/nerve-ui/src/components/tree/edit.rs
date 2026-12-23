//! The inline edit row: a single-line `TextArea` in the row, with the
//! consumer's validation error under it.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
    RenderOnce, SharedString, Styled, Window, deferred, div, rems,
};

use crate::focus::focus_on_mouse_down;
use crate::style::{Elevation, StyledExt, TextRole, radius};
use crate::text_area::{TextArea, open_menu_on_right_click};
use crate::theme::ActiveTheme;

/// The edit a row shows, handed to the consumer's `render_row` as
/// [`RowState::edit`](super::RowState::edit): put it where the name goes.
#[derive(Clone)]
pub struct RowEdit {
    pub field: Entity<TextArea>,
    /// The consumer's validation message for the current text.
    pub error: Option<SharedString>,
}

impl RowEdit {
    /// The styled field, filling the available width.
    pub fn element(&self) -> AnyElement {
        EditField { edit: self.clone() }.into_any_element()
    }
}

#[derive(IntoElement)]
struct EditField {
    edit: RowEdit,
}

impl RenderOnce for EditField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let handle = self.edit.field.read(cx).focus_handle_ref().clone();
        let focused = handle.contains_focused(window, cx);
        let border = if self.edit.error.is_some() {
            c.destructive.border
        } else if focused {
            c.border.focused
        } else {
            c.border.input
        };
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(rems(1.25))
            .px_1()
            .rounded(radius::SM)
            .border_1()
            .border_color(border)
            .bg(c.surface.well)
            .text_role(TextRole::Ui)
            .text_color(c.text.default)
            .on_mouse_down(MouseButton::Left, focus_on_mouse_down(handle))
            .on_mouse_down(
                MouseButton::Right,
                open_menu_on_right_click(&self.edit.field),
            )
            .child(div().size_full().overflow_hidden().child(self.edit.field))
            .when_some(self.edit.error, |el, error| {
                // Over the rows below, which paint after this one.
                el.child(deferred(
                    div()
                        .absolute()
                        .top(rems(1.25))
                        .left_0()
                        .elevation(Elevation::Elevated, cx)
                        .px_2()
                        .py_1()
                        .text_role(TextRole::Caption)
                        .text_color(c.destructive.fg)
                        .child(error),
                ))
            })
    }
}
