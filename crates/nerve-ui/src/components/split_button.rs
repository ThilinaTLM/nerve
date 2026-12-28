//! An action joined to a menu of its variants: Approve with "Allow in this
//! conversation", a merge with its methods. One outline and fill hold both
//! halves; each half is its own button with its own hover and focus.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, Window, anchored, deferred, div, point, prelude::FluentBuilder, px, transparent_black,
};

use crate::components::button::SplitPart;
use crate::components::{
    ButtonLike, ButtonStyle, ContextMenu, MenuEntry, Popover, PopoverPlacement,
};
use crate::icon::{Icon, IconName, Spinner};
use crate::style::{ControlSize, IconSize, radius};
use crate::theme::ActiveTheme;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct SplitButton {
    id: ElementId,
    label: SharedString,
    menu_label: SharedString,
    icon: Option<IconName>,
    busy: bool,
    style: ButtonStyle,
    size: ControlSize,
    disabled: bool,
    action_disabled: bool,
    tooltip: Option<SharedString>,
    on_click: Option<ClickHandler>,
    menu: Vec<MenuEntry>,
}

impl SplitButton {
    /// `menu_label` is the chevron's accessible name ("Approval options").
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        menu_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            menu_label: menu_label.into(),
            icon: None,
            busy: false,
            style: ButtonStyle::Solid,
            size: ControlSize::default(),
            disabled: false,
            action_disabled: false,
            tooltip: None,
            on_click: None,
            menu: Vec::new(),
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Shows a spinner in place of the icon. It does not disable the button.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Disables the action and the menu.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Disables only the action, when the menu still has something to offer
    /// (a blocked merge that can be bypassed).
    pub fn action_disabled(mut self, disabled: bool) -> Self {
        self.action_disabled = disabled;
        self
    }

    /// A tooltip on the action, also while it is disabled, to say why. The
    /// chevron has none, because it would cover the menu.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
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

impl RenderOnce for SplitButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let open = window.use_keyed_state(
            ElementId::Name(format!("{}:open", self.id).into()),
            cx,
            |_, _| false,
        );
        let has_menu = !self.menu.is_empty();
        let is_open = *open.read(cx) && has_menu && !self.disabled;
        let view = window.current_view();
        let set_open = move |value: bool, cx: &mut App| {
            open.update(cx, |open, _| *open = value);
            cx.notify(view);
        };

        let action_disabled = self.disabled || self.action_disabled;
        let all_disabled = self.disabled || (self.action_disabled && !has_menu);
        let c = &cx.theme().colors;
        let colors = self.style.colors(cx);
        let bordered = match self.style {
            // Without an outline its faint fill does not hold two halves together.
            ButtonStyle::Destructive => Some(c.destructive.border),
            _ => colors.border,
        };
        let (bg, border) = match (all_disabled, self.style) {
            (false, _) | (true, ButtonStyle::Outlined) => (colors.bg, bordered),
            (true, _) => (c.element.disabled, None),
        };
        let divider = if all_disabled {
            c.border.default
        } else if self.style.is_solid() {
            colors.fg.opacity(0.3)
        } else {
            border.unwrap_or(c.border.default)
        };
        let color = |disabled: bool| {
            if disabled { c.text.disabled } else { colors.fg }
        };
        let action_fg = color(action_disabled);
        let menu_fg = color(self.disabled);

        let close = set_open.clone();
        let action = ButtonLike::new(
            ElementId::Name(format!("{}:main", self.id).into()),
            self.label.clone(),
        )
        .split_part(if has_menu {
            SplitPart::Action
        } else {
            SplitPart::Whole
        })
        .style(self.style)
        .size(self.size)
        .disabled(action_disabled)
        .when_some(self.tooltip.filter(|_| !is_open), |el, text| {
            el.tooltip(text, None)
        })
        .when_some(self.on_click, |el, handler| {
            el.on_click(move |event, window, cx| {
                // The popover counts this half as its trigger, so a click
                // here does not dismiss it.
                close(false, cx);
                handler(event, window, cx)
            })
        })
        .map(|el| {
            if self.busy {
                el.child(Spinner::new().size(IconSize::Small).color(action_fg))
            } else {
                el.children(
                    self.icon
                        .map(|icon| Icon::new(icon).size(IconSize::Small).color(action_fg)),
                )
            }
        })
        .child(
            div()
                .when(self.style.is_solid(), |el| {
                    el.font_weight(FontWeight::MEDIUM)
                })
                .child(self.label),
        );
        let frame = div()
            .flex()
            .flex_none()
            .h(self.size.height())
            .rounded(radius::MD)
            .border_1()
            .border_color(border.unwrap_or(transparent_black()))
            .bg(bg)
            .child(action);
        if !has_menu {
            return frame.into_any_element();
        }

        let toggle = set_open.clone();
        let chevron = ButtonLike::new(
            ElementId::Name(format!("{}:menu", self.id).into()),
            self.menu_label.clone(),
        )
        .split_part(SplitPart::Menu)
        .style(self.style)
        .size(self.size)
        .square()
        .disabled(self.disabled)
        .expanded(is_open)
        .on_click(move |_, _, cx| toggle(!is_open, cx))
        .child(
            Icon::new(IconName::ChevronDown)
                .size(IconSize::Small)
                .color(menu_fg),
        );
        let frame = frame
            .child(div().flex_none().w(px(1.)).h_full().bg(divider))
            .child(chevron);
        let dismiss = set_open.clone();
        let menu = is_open.then(|| {
            ContextMenu::new(format!("{}-menu", self.id), self.menu)
                .aria_label(self.menu_label)
                .focus_first()
                .on_dismiss(move |_, cx| set_open(false, cx))
        });
        if crate::phone::is_phone(window) {
            // The menu is a sheet of its own there; in a popover's sheet it would lie
            // below the screen.
            return div()
                .flex_none()
                .child(frame)
                .children(menu.map(|menu| {
                    deferred(anchored().position(point(px(0.), px(0.))).child(menu))
                        .with_priority(2)
                }))
                .into_any_element();
        }
        Popover::new(
            ElementId::Name(format!("{}:popover", self.id).into()),
            frame,
        )
        .placement(PopoverPlacement::BelowEnd)
        .when_some(menu, |p, menu| {
            p.content(div().min_w(gpui::rems(14.)).child(menu))
        })
        .on_dismiss(move |_, cx| dismiss(false, cx))
        .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/split_button.rs"]
mod tests;
