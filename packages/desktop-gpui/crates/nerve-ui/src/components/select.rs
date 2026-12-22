//! A dropdown of fixed options (the ui-kit's `SelectField`): an outlined
//! trigger showing the current label, and a popover list with a check on
//! the selected option. Open state is kept per id.

use std::rc::Rc;

use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, rems,
};

use crate::components::{Button, ButtonLike, ButtonStyle, Popover, PopoverPlacement};
use crate::icon::{Icon, IconName};
use crate::label::{Label, TextColor};
use crate::style::{ControlSize, IconSize, StyledExt, TextRole};

type ChangeHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Select {
    id: SharedString,
    label: SharedString,
    /// (value, label)
    options: Vec<(SharedString, SharedString)>,
    selected: SharedString,
    /// Trigger text while `selected` is not one of the options.
    placeholder: SharedString,
    /// Second lines of options, by value.
    details: Vec<(SharedString, SharedString)>,
    full_width: bool,
    disabled: bool,
    on_change: Option<ChangeHandler>,
}

impl Select {
    /// `label` is the accessible name.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        options: Vec<(SharedString, SharedString)>,
        selected: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options,
            selected: selected.into(),
            placeholder: SharedString::default(),
            details: Vec::new(),
            full_width: false,
            disabled: false,
            on_change: None,
        }
    }

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// A muted second line under the option `value`.
    pub fn detail(mut self, value: impl Into<SharedString>, text: impl Into<SharedString>) -> Self {
        self.details.push((value.into(), text.into()));
        self
    }

    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let open = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let is_open = *open.read(cx) && !self.disabled;
        let current = self
            .options
            .iter()
            .find(|(v, _)| *v == self.selected)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| self.placeholder.clone());
        let toggle = open.clone();
        let trigger = div().when(self.full_width, |el| el.w_full()).child(
            Button::new(SharedString::from(format!("{}-trigger", self.id)), current)
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Medium)
                .trailing_icon(IconName::ChevronDown)
                .selected(is_open)
                .disabled(self.disabled)
                .when(self.full_width, Button::spread)
                .on_click(move |_, _, cx| {
                    toggle.update(cx, |o, cx| {
                        *o = !*o;
                        cx.notify();
                    })
                }),
        );
        let dismiss = open.clone();
        let options = self.options.clone();
        let selected = self.selected.clone();
        let details = self.details.clone();
        let handler = self.on_change.clone();
        let id = self.id.clone();
        Popover::new(SharedString::from(format!("{}-popover", self.id)), trigger)
            .placement(PopoverPlacement::BelowStart)
            .when(is_open, |p| {
                p.content(
                    div()
                        .id(SharedString::from(format!("{id}-list")))
                        .role(Role::ListBox)
                        .aria_label(self.label.clone())
                        .v_flex()
                        .min_w(rems(12.))
                        .max_w(rems(24.))
                        .p_1()
                        .children(options.into_iter().enumerate().map(|(ix, (value, label))| {
                            let on = value == selected;
                            let handler = handler.clone();
                            let close = open.clone();
                            let detail = details
                                .iter()
                                .find(|(v, _)| *v == value)
                                .map(|(_, d)| d.clone());
                            ButtonLike::new(SharedString::from(format!("{id}-{ix}")), label.clone())
                                .role(Role::ListBoxOption)
                                .size(ControlSize::Medium)
                                .when(detail.is_some(), ButtonLike::auto_height)
                                .selected(on)
                                .full_width()
                                .on_click(move |_, window, cx| {
                                    if let Some(h) = &handler {
                                        h(&value, window, cx);
                                    }
                                    close.update(cx, |o, cx| {
                                        *o = false;
                                        cx.notify();
                                    });
                                })
                                .child(
                                    div()
                                        .h_flex()
                                        .w_full()
                                        .gap_2()
                                        .child(
                                            div()
                                                .v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .child(Label::new(label))
                                                .children(detail.map(|d| {
                                                    Label::new(d)
                                                        .role(TextRole::Caption)
                                                        .color(TextColor::Muted)
                                                })),
                                        )
                                        .when(on, |el| {
                                            el.child(
                                                Icon::new(IconName::Check)
                                                    .size(IconSize::Small)
                                                    .color(TextColor::Accent),
                                            )
                                        }),
                                )
                        })),
                )
            })
            .on_dismiss(move |_, cx| {
                dismiss.update(cx, |o, cx| {
                    *o = false;
                    cx.notify();
                })
            })
    }
}
