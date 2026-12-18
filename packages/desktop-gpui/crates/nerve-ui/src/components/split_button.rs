//! A primary action joined to a menu of its variants (the ui-kit's
//! `SplitButton`): Approve with "Allow in this conversation", Accept with
//! "Choose model & implement". The chevron opens a [`ContextMenu`] below.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::components::{
    ButtonLike, ButtonStyle, ContextMenu, MenuEntry, Popover, PopoverPlacement,
};
use crate::icon::{Icon, IconName};
use crate::style::{ControlSize, IconSize};
use crate::theme::ActiveTheme;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct SplitButton {
    id: ElementId,
    name: SharedString,
    trigger_label: SharedString,
    style: ButtonStyle,
    size: ControlSize,
    disabled: bool,
    children: Vec<AnyElement>,
    on_click: Option<ClickHandler>,
    menu: Vec<MenuEntry>,
}

impl SplitButton {
    /// `name` is the main action's accessible name, `trigger_label` the
    /// chevron's ("Approval options").
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        trigger_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            trigger_label: trigger_label.into(),
            style: ButtonStyle::Solid,
            size: ControlSize::default(),
            disabled: false,
            children: Vec::new(),
            on_click: None,
            menu: Vec::new(),
        }
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// The menu's entries; the chevron shows only when there are some.
    pub fn menu(mut self, entries: Vec<MenuEntry>) -> Self {
        self.menu = entries;
        self
    }
}

impl ParentElement for SplitButton {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements)
    }
}

impl RenderOnce for SplitButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let open = window.use_keyed_state(
            ElementId::Name(format!("{}:open", self.id).into()),
            cx,
            |_, _| false,
        );
        let is_open = *open.read(cx) && !self.disabled;
        let view = window.current_view();
        let set_open = {
            let open = open.clone();
            move |value: bool, cx: &mut App| {
                open.update(cx, |open, _| *open = value);
                cx.notify(view);
            }
        };
        let main = ButtonLike::new(
            ElementId::Name(format!("{}:main", self.id).into()),
            self.name,
        )
        .style(self.style)
        .size(self.size)
        .disabled(self.disabled)
        .when_some(self.on_click, |el, handler| {
            el.on_click(move |event, window, cx| handler(event, window, cx))
        })
        .children(self.children);
        if self.menu.is_empty() {
            return div().child(main).into_any_element();
        }
        let fg = if self.disabled {
            cx.theme().colors.text.disabled
        } else if self.style == ButtonStyle::Solid {
            cx.theme().colors.solid.on_accent
        } else {
            cx.theme().colors.text.default
        };
        let toggle = set_open.clone();
        let trigger = ButtonLike::new(
            ElementId::Name(format!("{}:menu", self.id).into()),
            self.trigger_label.clone(),
        )
        .style(self.style)
        .size(self.size)
        .square()
        .disabled(self.disabled)
        .expanded(is_open)
        .on_click(move |_, _, cx| toggle(!is_open, cx))
        .child(
            Icon::new(IconName::ChevronDown)
                .size(IconSize::Small)
                .color(fg),
        );
        let dismiss = set_open.clone();
        let close = set_open;
        let menu_name = self.trigger_label;
        let menu = ContextMenu::new(format!("{}-menu", self.id), self.menu)
            .aria_label(menu_name)
            .focus_first()
            .on_dismiss(move |_, cx| close(false, cx));
        // Two buttons with a hairline seam: gpui clips to rectangles, so a
        // shared rounded outline would need its own drawing.
        div()
            .flex()
            .flex_none()
            .gap(px(1.))
            .child(main)
            .child(
                Popover::new(
                    ElementId::Name(format!("{}:popover", self.id).into()),
                    trigger,
                )
                .placement(PopoverPlacement::BelowEnd)
                .when(is_open, |p| {
                    p.content(div().min_w(gpui::rems(14.)).child(menu))
                })
                .on_dismiss(move |_, cx| dismiss(false, cx)),
            )
            .into_any_element()
    }
}
