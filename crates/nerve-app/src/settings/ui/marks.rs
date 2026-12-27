//! The marks of a layered page: the ↺ of a changed value, the briefcase of
//! a row the project overrides, and the header's "Project overrides" switch.

use std::rc::Rc;

use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nerve_ui::prelude::*;

/// Marks a value that differs from where it would otherwise come from, and
/// puts that value back; `label` names it.
type Handler = Rc<dyn Fn(&mut Window, &mut App)>;
type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ChangeIndicator {
    id: SharedString,
    label: SharedString,
    disabled: bool,
    on_reset: Handler,
}

impl ChangeIndicator {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        on_reset: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            disabled: false,
            on_reset: Rc::new(on_reset),
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for ChangeIndicator {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let on_reset = self.on_reset;
        IconButton::new(self.id, IconName::RotateCcw, self.label)
            .tooltip(None)
            .size(ControlSize::Small)
            .disabled(self.disabled)
            .on_click(move |_, window, cx| on_reset(window, cx))
    }
}

/// After a row title while the project column is hidden.
#[derive(IntoElement)]
pub struct ProjectOverrideMark {
    id: SharedString,
    project: SharedString,
}

impl ProjectOverrideMark {
    pub fn new(id: impl Into<SharedString>, project: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            project: project.into(),
        }
    }
}

impl RenderOnce for ProjectOverrideMark {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .id(self.id)
            .role(Role::Image)
            .aria_label("Overridden in this project")
            .child(
                Icon::new(IconName::BriefcaseBusiness)
                    .size(IconSize::XSmall)
                    .color(TextColor::Accent),
            )
            .tooltip(Tooltip::text(format!(
                "Overridden in this project ({})",
                self.project
            )))
    }
}

/// The header switch of the User-only pages; the badge counts the settings
/// the project changes and is hidden at 0.
#[derive(IntoElement)]
pub struct ProjectColumnsToggle {
    shown: bool,
    count: usize,
    on_toggle: ToggleHandler,
}

impl ProjectColumnsToggle {
    pub fn new(
        shown: bool,
        count: usize,
        on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            shown,
            count,
            on_toggle: Rc::new(on_toggle),
        }
    }

    fn tip(count: usize) -> String {
        let changes = match count {
            0 => "The project uses all of yours.".to_string(),
            1 => "The project changes 1 setting.".to_string(),
            n => format!("The project changes {n} settings."),
        };
        format!("Show this project's values next to yours. {changes}")
    }
}

impl RenderOnce for ProjectColumnsToggle {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let on_toggle = self.on_toggle;
        div()
            .id("project-columns")
            .h_flex()
            .flex_none()
            .gap_1p5()
            .child(
                Switch::new("project-columns-switch", "Project overrides", self.shown)
                    .on_toggle(move |on, window, cx| on_toggle(on, window, cx)),
            )
            .when(self.count > 0, |el| {
                el.child(Badge::new(self.count.to_string()).tone(Tone::Brand))
            })
            .tooltip(Tooltip::text(Self::tip(self.count)))
    }
}
