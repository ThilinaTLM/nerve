use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::icon::{Icon, IconName};
use crate::style::{
    CONTROL_HEIGHT, CONTROL_HEIGHT_SM, ICON_ACTION_SIZE, StyledExt, TextRole, radius,
};
use crate::theme::ActiveTheme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    /// Solid brand fill for the one primary action.
    Primary,
    /// Bordered, flat.
    #[default]
    Outline,
    /// No chrome until hovered.
    Ghost,
    /// Solid destructive fill.
    Destructive,
}

/// Exactly the four sizes ui-kit has: `default`, `sm`, `icon`, `icon-sm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ButtonSize {
    #[default]
    Default,
    Sm,
    Icon,
    IconSm,
}

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: Option<SharedString>,
    name: SharedString,
    icon: Option<IconName>,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        let label: SharedString = label.into();
        Self {
            id: id.into(),
            name: label.clone(),
            label: Some(label),
            icon: None,
            variant: ButtonVariant::default(),
            size: ButtonSize::default(),
            disabled: false,
            on_click: None,
        }
    }

    /// An icon-only button. `name` is its accessible name (what a screen
    /// reader announces), since there is no visible label.
    pub fn icon(id: impl Into<ElementId>, icon: IconName, name: impl Into<SharedString>) -> Self {
        Self {
            label: None,
            name: name.into(),
            icon: Some(icon),
            size: ButtonSize::Icon,
            ..Self::new(id, "")
        }
    }

    pub fn leading_icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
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
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        let (bg, fg, border, hover): (Option<Hsla>, Hsla, Option<Hsla>, Hsla) = match self.variant {
            ButtonVariant::Primary => (
                Some(c.primary),
                c.primary_foreground,
                None,
                c.primary.opacity(0.9),
            ),
            ButtonVariant::Outline => (
                Some(c.input_background),
                c.foreground,
                Some(c.border),
                c.hover,
            ),
            ButtonVariant::Ghost => (None, c.foreground, None, c.hover),
            ButtonVariant::Destructive => (
                Some(c.destructive_solid),
                c.destructive_solid_foreground,
                None,
                c.destructive_solid.opacity(0.9),
            ),
        };
        let height = match self.size {
            ButtonSize::Default | ButtonSize::Icon => CONTROL_HEIGHT,
            ButtonSize::Sm | ButtonSize::IconSm => CONTROL_HEIGHT_SM,
        };
        let icon_only = matches!(self.size, ButtonSize::Icon | ButtonSize::IconSm);
        let icon_color = if self.variant == ButtonVariant::Ghost {
            c.muted_foreground
        } else {
            fg
        };

        let mut el = div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.name)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap_1p5()
            .h(height)
            .rounded(radius::MD)
            .text_role(TextRole::Ui)
            .font_weight(FontWeight::MEDIUM)
            .text_color(fg);
        el = if icon_only {
            el.w(height)
        } else {
            el.px(if self.size == ButtonSize::Sm {
                px(8.)
            } else {
                px(12.)
            })
        };
        if let Some(bg) = bg {
            el = el.bg(bg);
        }
        if let Some(border) = border {
            el = el.border_1().border_color(border);
        }
        if self.disabled {
            el = el.opacity(0.5);
        } else {
            el = el.cursor_pointer().hover(move |s| s.bg(hover));
            if let Some(handler) = self.on_click {
                el = el.on_click(handler);
            }
        }
        el.when_some(self.icon, |el, icon| {
            el.child(
                Icon::new(icon)
                    .size(px(if icon_only && height == CONTROL_HEIGHT {
                        16.
                    } else {
                        14.
                    }))
                    .color(icon_color),
            )
        })
        .when_some(self.label.filter(|_| !icon_only), |el, label| {
            el.child(label)
        })
    }
}

/// The 24px quiet icon button used in rows and headers.
#[derive(IntoElement)]
pub struct IconAction {
    id: ElementId,
    icon: IconName,
    name: SharedString,
    on_click: Option<ClickHandler>,
}

impl IconAction {
    /// `name` is the accessible name; the action has no visible label.
    pub fn new(id: impl Into<ElementId>, icon: IconName, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            name: name.into(),
            on_click: None,
        }
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for IconAction {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        let hover = c.hover;
        let fg = c.foreground;
        div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.name)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(ICON_ACTION_SIZE)
            .rounded(radius::MD)
            .cursor_pointer()
            .text_color(c.muted_foreground)
            .hover(move |s| s.bg(hover).text_color(fg))
            .child(Icon::new(self.icon).size(px(14.)).color(c.muted_foreground))
            .when_some(self.on_click, |el, handler| el.on_click(handler))
    }
}
