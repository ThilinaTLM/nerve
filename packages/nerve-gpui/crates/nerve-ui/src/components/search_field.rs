//! `SearchField`: the bordered search box (muted magnifier + single-line
//! [`TextArea`]) shared by the Picker and list panels. The caller owns the
//! `TextArea` entity; the border turns accent while it has focus.

use gpui::{
    App, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, RenderOnce, Styled,
    Window, div,
};

use crate::focus::focus_on_mouse_down;
use crate::icon::{Icon, IconName};
use crate::label::TextColor;
use crate::style::{ControlSize, IconSize, StyledExt, TextRole, radius};
use crate::text_area::{TextArea, open_menu_on_right_click};
use crate::theme::ActiveTheme;

#[derive(IntoElement)]
pub struct SearchField {
    input: Entity<TextArea>,
}

impl SearchField {
    pub fn new(input: &Entity<TextArea>) -> Self {
        Self {
            input: input.clone(),
        }
    }
}

impl RenderOnce for SearchField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        let handle = self.input.read(cx).focus_handle_ref().clone();
        let border = if handle.contains_focused(window, cx) {
            c.text.accent
        } else {
            c.border.input
        };
        div()
            .h_flex()
            .h(ControlSize::Large.height())
            .gap_2()
            .px_2()
            .rounded(radius::MD)
            .border_1()
            .border_color(border)
            .text_role(TextRole::Ui)
            .text_color(c.text.default)
            // A click anywhere in the box focuses the field.
            .on_mouse_down(MouseButton::Left, focus_on_mouse_down(handle))
            .on_mouse_down(MouseButton::Right, open_menu_on_right_click(&self.input))
            .child(
                Icon::new(IconName::Search)
                    .size(IconSize::Medium)
                    .color(TextColor::Muted),
            )
            .child(div().flex_1().min_w_0().child(self.input))
    }
}
