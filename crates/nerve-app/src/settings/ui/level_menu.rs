//! An action that applies to a layer ("New profile", "Customize"): a plain
//! button without a project, a User / Project menu with one (the web's
//! `LevelMenu`).

use std::rc::Rc;

use gpui::{
    App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder, rems,
};
use nerve_ui::components::{ContextMenu, MenuEntry, Popover, PopoverPlacement};
use nerve_ui::prelude::*;

use crate::settings::layered::Layer;

type Handler = Rc<dyn Fn(Layer, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct LevelMenu {
    id: SharedString,
    label: SharedString,
    icon: Option<IconName>,
    project: bool,
    disabled: bool,
    on_select: Option<Handler>,
}

impl LevelMenu {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            project: false,
            disabled: false,
            on_select: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Whether a project is open; without one the action applies to User.
    pub fn project(mut self, open: bool) -> Self {
        self.project = open;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(Layer, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for LevelMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut button = Button::new(self.id.clone(), self.label.clone())
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .disabled(self.disabled);
        if let Some(icon) = self.icon {
            button = button.icon(icon);
        }
        let handler = self.on_select;
        if !self.project {
            return button
                .on_click(move |_, window, cx| {
                    if let Some(handler) = &handler {
                        handler(Layer::User, window, cx);
                    }
                })
                .into_any_element();
        }
        let open = window.use_keyed_state(
            ElementId::Name(format!("{}:open", self.id).into()),
            cx,
            |_, _| false,
        );
        let is_open = *open.read(cx) && !self.disabled;
        let view = window.current_view();
        let set_open = move |value: bool, cx: &mut App| {
            open.update(cx, |open, _| *open = value);
            cx.notify(view);
        };
        let toggle = set_open.clone();
        let trigger = button
            .trailing_icon(IconName::ChevronDown)
            .selected(is_open)
            .on_click(move |_, _, cx| toggle(!is_open, cx));
        let entries = [("User", Layer::User), ("Project", Layer::Project)]
            .map(|(label, layer)| {
                let handler = handler.clone();
                MenuEntry::item(label, move |window, cx| {
                    if let Some(handler) = &handler {
                        handler(layer, window, cx);
                    }
                })
            })
            .into_iter()
            .collect();
        let dismiss = set_open.clone();
        let menu = ContextMenu::new(format!("{}-menu", self.id), entries)
            .aria_label(self.label)
            .focus_first()
            .on_dismiss(move |_, cx| set_open(false, cx));
        Popover::new(
            ElementId::Name(format!("{}:popover", self.id).into()),
            trigger,
        )
        .placement(PopoverPlacement::BelowEnd)
        .when(is_open, |p| p.content(div().min_w(rems(12.)).child(menu)))
        .on_dismiss(move |_, cx| dismiss(false, cx))
        .into_any_element()
    }
}
