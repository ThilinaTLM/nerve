use std::rc::Rc;

use gpui::{
    App, ElementId, IntoElement, ParentElement, RenderOnce, Role, SharedString, Styled, Window,
    div, prelude::FluentBuilder,
};

use crate::components::ButtonLike;
use crate::icon::{Icon, IconName};
use crate::label::{Label, TextColor};
use crate::style::{ControlSize, IconSize, StyledExt};

type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App) + 'static>;

/// One of several view options in a popover: a plain check mark before the
/// label when on, an empty slot when off. The whole row toggles and the
/// popover stays open. A lone option, settings and dialogs use
/// [`Switch`](crate::components::Switch).
#[derive(IntoElement)]
pub struct CheckRow {
    id: ElementId,
    label: SharedString,
    on: bool,
    on_toggle: Option<ToggleHandler>,
}

impl CheckRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on,
            on_toggle: None,
        }
    }

    /// Called with the new state.
    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for CheckRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let on = self.on;
        ButtonLike::new(self.id, self.label.clone())
            .role(Role::CheckBox)
            .size(ControlSize::Medium)
            .toggled(on)
            .full_width()
            .when_some(self.on_toggle, |row, handler| {
                row.on_click(move |_, window, cx| handler(!on, window, cx))
            })
            .child(
                div()
                    .h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .size(IconSize::Medium.rems())
                            .when(on, |el| {
                                el.child(
                                    Icon::new(IconName::Check)
                                        .size(IconSize::Medium)
                                        .color(TextColor::Accent),
                                )
                            }),
                    )
                    .child(Label::new(self.label).truncate()),
            )
    }
}
