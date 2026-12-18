//! A vertical group of radio options with a label and an optional detail
//! line each (the ui-kit's `RadioGroupField`).

use std::rc::Rc;

use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, rems,
};

use crate::components::ButtonLike;
use crate::label::Label;
use crate::style::{ControlSize, StyledExt, TextRole};
use crate::theme::ActiveTheme;

type ChangeHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

#[derive(Clone)]
pub struct RadioOption {
    pub value: SharedString,
    pub label: SharedString,
    pub detail: Option<SharedString>,
}

impl RadioOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            detail: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

#[derive(IntoElement)]
pub struct RadioGroup {
    id: SharedString,
    label: SharedString,
    options: Vec<RadioOption>,
    selected: SharedString,
    on_change: Option<ChangeHandler>,
}

impl RadioGroup {
    /// `label` is the group's accessible name.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        options: Vec<RadioOption>,
        selected: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options,
            selected: selected.into(),
            on_change: None,
        }
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for RadioGroup {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let id = self.id.clone();
        div()
            .id(self.id)
            .role(Role::RadioGroup)
            .aria_label(self.label)
            .v_flex()
            .gap_0p5()
            .children(self.options.into_iter().enumerate().map(|(ix, option)| {
                let on = option.value == self.selected;
                let handler = self.on_change.clone();
                let value = option.value.clone();
                let mut row = ButtonLike::new(
                    SharedString::from(format!("{id}-{ix}")),
                    option.label.clone(),
                )
                .role(Role::RadioButton)
                .size(ControlSize::Medium)
                .toggled(on)
                .full_width();
                if option.detail.is_some() {
                    row = row.auto_height();
                }
                if let Some(handler) = handler {
                    row = row.on_click(move |_, window, cx| handler(&value, window, cx));
                }
                row.child(
                    div()
                        .h_flex()
                        .items_start()
                        .gap_2()
                        .w_full()
                        .child(
                            div().h(TextRole::Ui.line_height()).h_flex().child(
                                div()
                                    .size(rems(0.875))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(if on { c.solid.accent } else { c.border.input })
                                    .h_flex()
                                    .justify_center()
                                    .when(on, |el| {
                                        el.child(
                                            div()
                                                .size(rems(0.4375))
                                                .rounded_full()
                                                .bg(c.solid.accent),
                                        )
                                    }),
                            ),
                        )
                        .child(
                            div()
                                .v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(Label::new(option.label))
                                .when_some(option.detail, |el, detail| {
                                    el.child(
                                        div()
                                            .text_role(TextRole::Caption)
                                            .text_color(c.text.muted)
                                            .child(detail),
                                    )
                                }),
                        ),
                )
            }))
    }
}
