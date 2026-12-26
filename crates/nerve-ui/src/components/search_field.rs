//! `SearchField`: the search box (muted magnifier + single-line
//! [`TextArea`]) shared by the Picker, dialogs and list panels. The caller
//! owns the `TextArea` entity.

use gpui::{
    AnyElement, App, Entity, IntoElement, ParentElement, RenderOnce, Styled, Window, div, px,
};

use super::form_field::field_box;
use crate::icon::{Icon, IconName};
use crate::label::TextColor;
use crate::style::IconSize;
use crate::text_area::{EditingMenu, TextArea};

#[derive(IntoElement)]
pub struct SearchField {
    input: Entity<TextArea>,
    invalid: bool,
    suffix: Option<AnyElement>,
}

impl SearchField {
    pub fn new(input: &Entity<TextArea>) -> Self {
        Self {
            input: input.clone(),
            invalid: false,
            suffix: None,
        }
    }

    /// Controls inside the box after the text, such as
    /// [`FindToggle`](super::FindToggle)s.
    pub fn suffix(mut self, suffix: impl IntoElement) -> Self {
        self.suffix = Some(suffix.into_any_element());
        self
    }

    /// Outlines the field: its text cannot be searched for.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }
}

impl RenderOnce for SearchField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle = self.input.read(cx).focus_handle_ref().clone();
        field_box(&handle, self.invalid, window, cx)
            .editing_menu(&self.input)
            .child(
                Icon::new(IconName::Search)
                    .size(IconSize::Medium)
                    .color(TextColor::Muted),
            )
            .child(div().flex_1().min_w_0().child(self.input))
            .children(
                self.suffix
                    .map(|suffix| div().flex_none().mr(px(-4.)).child(suffix)),
            )
    }
}
