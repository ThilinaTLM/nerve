use std::rc::Rc;

use gpui::{
    App, ElementId, IntoElement, ParentElement, RenderOnce, Role, SharedString, Styled, Window,
    div, prelude::FluentBuilder, rems,
};

use crate::components::ButtonLike;
use crate::label::{Label, TextColor};
use crate::style::{ControlSize, StyledExt, TextRole};
use crate::theme::ActiveTheme;

type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App) + 'static>;

/// An on/off switch with a label (and optional description), built on
/// [`ButtonLike`]: the whole row toggles, Enter/Space work, and it reports
/// `Role::Switch` with its toggled state. The track is an outlined pill as
/// tall as a [`Checkbox`](crate::components::Checkbox); only the knob is
/// solid. A list of view options in a popover uses
/// [`CheckRow`](crate::components::CheckRow) instead.
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    label: SharedString,
    description: Option<SharedString>,
    on: bool,
    disabled: bool,
    full_width: bool,
    hide_label: bool,
    on_toggle: Option<ToggleHandler>,
}

impl Switch {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            on,
            disabled: false,
            full_width: false,
            hide_label: false,
            on_toggle: None,
        }
    }

    /// A muted second line under the label.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Label on the left edge, track on the right edge.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// Draws only the track; the label stays the accessible name (a row
    /// that already shows it).
    pub fn hide_label(mut self) -> Self {
        self.hide_label = true;
        self
    }

    /// Called with the new state.
    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        let accent = c.solid.accent;
        let (track, border, knob) = match (self.on, self.disabled) {
            (true, false) => (accent.opacity(0.2), accent, accent),
            (true, true) => (
                accent.opacity(0.1),
                accent.opacity(0.5),
                accent.opacity(0.5),
            ),
            (false, false) => (gpui::transparent_black(), c.border.input, c.text.muted),
            (false, true) => (gpui::transparent_black(), c.border.variant, c.text.disabled),
        };
        let on = self.on;
        let mut base = ButtonLike::new(self.id, self.label.clone())
            .role(Role::Switch)
            .size(ControlSize::Medium)
            .toggled(on)
            .disabled(self.disabled);
        if self.description.is_some() {
            base = base.auto_height();
        }
        if self.full_width {
            base = base.full_width();
        }
        if let Some(handler) = self.on_toggle {
            base = base.on_click(move |_, window, cx| handler(!on, window, cx));
        }
        let text_color = if self.disabled {
            TextColor::Disabled
        } else {
            TextColor::Default
        };
        let hide_label = self.hide_label;
        base.child(
            div()
                .h_flex()
                .flex_1()
                .min_w_0()
                .gap_3()
                .when(!hide_label, |el| {
                    el.child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(Label::new(self.label).color(text_color).truncate())
                            .when_some(self.description, |el, description| {
                                el.child(
                                    Label::new(description)
                                        .role(TextRole::Caption)
                                        .color(TextColor::Muted)
                                        .truncate(),
                                )
                            }),
                    )
                })
                .child(
                    div()
                        .h_flex()
                        .flex_none()
                        .w(rems(1.5))
                        .h(rems(0.875))
                        .p(rems(0.125))
                        .rounded_full()
                        .border_1()
                        .border_color(border)
                        .bg(track)
                        .when(on, |el| el.justify_end())
                        .child(div().size(rems(0.5)).rounded_full().bg(knob)),
                ),
        )
    }
}
