//! `ButtonLike`, the interaction contract every clickable element is built
//! on, and the buttons on top of it (docs/ui/design-system.md §3).

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled,
    Toggled, Window, div, px,
};

use crate::components::Tooltip;
use crate::icon::{Icon, IconName};
use crate::press::press_tint;
use crate::style::{ControlSize, IconSize, StyledExt, TextRole, radius};
use crate::theme::{ActiveTheme, Tone};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ButtonStyle {
    /// Transparent until hovered: rows, toolbars, icon buttons.
    #[default]
    Ghost,
    /// Filled with the element colour.
    Filled,
    /// Bordered, transparent.
    Outlined,
    /// A faint field-coloured fill, no border: the ui-kit's `outline`
    /// variant (`bg-input/30`, `hover:bg-input/50`), e.g. prompt
    /// suggestion chips.
    Soft,
    /// The chosen segment of a [`SegmentedControl`](super::SegmentedControl).
    Segment,
    /// Tinted with a status tone (e.g. "1 approval").
    Tinted(Tone),
    /// Solid accent fill for the one primary action in a view.
    Solid,
    /// Destructive action (Delete, Clean up): a faint destructive tint with
    /// destructive text, as the ui-kit's `destructive` button variant.
    Destructive,
    /// Transparent until hovered, destructive text (menu items).
    GhostDestructive,
}

pub(super) struct StateColors {
    pub bg: Hsla,
    hover: Hsla,
    active: Hsla,
    pub fg: Hsla,
    pub border: Option<Hsla>,
}

impl ButtonStyle {
    pub(super) fn colors(self, cx: &App) -> StateColors {
        let c = &cx.theme().colors;
        match self {
            ButtonStyle::Ghost => StateColors {
                bg: c.ghost.background,
                hover: c.ghost.hover,
                active: c.ghost.active,
                fg: c.text.default,
                border: None,
            },
            ButtonStyle::Filled => StateColors {
                bg: c.element.background,
                hover: c.element.hover,
                active: c.element.active,
                fg: c.text.default,
                border: None,
            },
            ButtonStyle::Outlined => StateColors {
                bg: c.ghost.background,
                hover: c.ghost.hover,
                active: c.ghost.active,
                fg: c.text.default,
                border: Some(c.border.default),
            },
            ButtonStyle::Soft => StateColors {
                bg: c.surface.field,
                hover: c.border.input.opacity(0.5),
                active: c.border.input.opacity(0.6),
                fg: c.text.default,
                border: None,
            },
            ButtonStyle::Segment => StateColors {
                bg: c.text.default.opacity(0.14),
                hover: c.text.default.opacity(0.14),
                active: c.text.default.opacity(0.14),
                fg: c.text.default,
                border: None,
            },
            ButtonStyle::Tinted(tone) => {
                let s = cx.theme().status(tone);
                StateColors {
                    bg: s.background,
                    hover: s.background.opacity(1.6),
                    active: s.background.opacity(2.2),
                    fg: s.fg,
                    border: Some(s.border),
                }
            }
            ButtonStyle::Solid => StateColors {
                bg: c.solid.accent,
                hover: c.solid.accent.opacity(0.88),
                active: c.solid.accent.opacity(0.78),
                fg: c.solid.on_accent,
                border: None,
            },
            ButtonStyle::Destructive => {
                let fg = c.destructive.fg;
                StateColors {
                    bg: fg.opacity(0.08),
                    hover: fg.opacity(0.15),
                    active: fg.opacity(0.22),
                    fg,
                    border: None,
                }
            }
            ButtonStyle::GhostDestructive => {
                let fg = c.destructive.fg;
                StateColors {
                    bg: c.ghost.background,
                    hover: fg.opacity(0.08),
                    active: fg.opacity(0.15),
                    fg,
                    border: None,
                }
            }
        }
    }

    pub(super) fn is_solid(self) -> bool {
        matches!(self, ButtonStyle::Solid)
    }
}

/// Which part of a [`SplitButton`](super::SplitButton) a button is. The split
/// button draws the outline and fill; the part lies over them, outline
/// included, and draws only its own tint and focus ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SplitPart {
    /// The action without a menu beside it.
    Whole,
    Action,
    Menu,
}

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// The interaction contract: hover, active, selected and disabled states, a
/// keyboard focus ring, Enter/Space activation, an AccessKit role and name.
/// Every clickable element is a `ButtonLike` (or wraps one) so these never
/// have to be remembered per component.
#[derive(IntoElement)]
pub struct ButtonLike {
    id: ElementId,
    name: SharedString,
    role: Role,
    style: ButtonStyle,
    size: ControlSize,
    selected: bool,
    expanded: Option<bool>,
    toggled: Option<bool>,
    disabled: bool,
    square: bool,
    full_width: bool,
    shrink: bool,
    center_content: bool,
    auto_height: bool,
    muted: bool,
    highlighted: bool,
    split_part: Option<SplitPart>,
    reveal_group: Option<SharedString>,
    focus_handle: Option<FocusHandle>,
    tooltip: Option<(SharedString, Option<SharedString>)>,
    on_click: Option<ClickHandler>,
    children: Vec<AnyElement>,
}

/// The hover group of a [`ButtonLike::muted`] button, for children that
/// brighten with it (`group_hover`).
pub const BUTTON_GROUP: &str = "button-like";

impl ButtonLike {
    /// `name` is the accessible name a screen reader announces.
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            role: Role::Button,
            style: ButtonStyle::default(),
            size: ControlSize::default(),
            selected: false,
            expanded: None,
            toggled: None,
            disabled: false,
            square: false,
            full_width: false,
            shrink: false,
            center_content: false,
            auto_height: false,
            muted: false,
            highlighted: false,
            split_part: None,
            reveal_group: None,
            focus_handle: None,
            tooltip: None,
            on_click: None,
            children: Vec::new(),
        }
    }

    /// A tooltip on hover, with an optional keyboard shortcut ("F", "Ctrl+0").
    pub fn tooltip(
        mut self,
        text: impl Into<SharedString>,
        shortcut: Option<SharedString>,
    ) -> Self {
        self.tooltip = Some((text.into(), shortcut));
        self
    }

    pub fn role(mut self, role: Role) -> Self {
        self.role = role;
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

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// For disclosures and items that open or collapse something.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// The checked state of switches, checkbox and radio menu items.
    pub fn toggled(mut self, toggled: bool) -> Self {
        self.toggled = Some(toggled);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Width equals height (icon buttons).
    pub fn square(mut self) -> Self {
        self.square = true;
        self
    }

    /// Gets narrower than its content when space is short; the content has to
    /// truncate.
    pub fn shrink(mut self) -> Self {
        self.shrink = true;
        self
    }

    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// Centers the children horizontally (e.g. a full-width text button).
    pub fn center_content(mut self) -> Self {
        self.center_content = true;
        self
    }

    /// Grows past the control height for two-line content (e.g. a row with
    /// a description); the control height becomes the minimum.
    pub fn auto_height(mut self) -> Self {
        self.auto_height = true;
        self
    }

    /// The keyboard highlight in a list (pickers): a focus outline and,
    /// unless selected, the hover tint.
    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }

    /// Draws the button as a part of a split button.
    pub(super) fn split_part(mut self, part: SplitPart) -> Self {
        self.split_part = Some(part);
        self
    }

    /// Muted text until hovered or selected (toolbar triggers). Children
    /// that set their own colour can follow with `group_hover(BUTTON_GROUP)`.
    pub fn muted(mut self) -> Self {
        self.muted = true;
        self
    }

    /// Focus through the owner's handle, so it can move focus here (menus
    /// moving between items with the arrow keys).
    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.focus_handle = Some(handle.clone());
        self
    }

    /// Hidden until `group` is hovered or the button has focus, so a
    /// keyboard user sees what they tabbed to (hover-revealed actions).
    pub fn visible_on_hover(mut self, group: impl Into<SharedString>) -> Self {
        // A finger cannot hover.
        if !crate::phone::touch_sizes() {
            self.reveal_group = Some(group.into());
        }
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

impl ButtonLike {
    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    pub fn is_selected(&self) -> bool {
        self.selected
    }

    /// The text and icon colour for the current style and state.
    fn foreground(&self, cx: &App) -> Hsla {
        if self.disabled {
            cx.theme().colors.text.disabled
        } else {
            self.style.colors(cx).fg
        }
    }
}

impl ParentElement for ButtonLike {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements)
    }
}

impl RenderOnce for ButtonLike {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut s = self.style.colors(cx);
        let c = &cx.theme().colors;
        let mut focus = c.border.focused;
        if self.split_part.is_some() {
            s = StateColors {
                bg: gpui::transparent_black(),
                hover: s.fg.opacity(0.1),
                active: s.fg.opacity(0.18),
                fg: s.fg,
                border: None,
            };
            // The ring is inside the fill here, where the accent would not show.
            if self.style.is_solid() {
                focus = s.fg;
            }
        }
        let selected_bg = c.ghost.selected;
        let height = self.size.height();
        let (bg, fg) = if self.disabled {
            let bg = if self.split_part.is_some() {
                s.bg
            } else if self.style == ButtonStyle::Ghost || self.style == ButtonStyle::Outlined {
                c.ghost.background
            } else {
                c.element.disabled
            };
            (bg, c.text.disabled)
        } else if self.selected && !self.style.is_solid() {
            (selected_bg, s.fg)
        } else if self.highlighted {
            (s.hover, s.fg)
        } else if self.split_part.is_some() && self.expanded == Some(true) {
            (s.active, s.fg)
        } else if self.muted {
            (s.bg, c.text.muted)
        } else {
            (s.bg, s.fg)
        };
        let hover_fg = s.fg;
        let muted = self.muted && !self.disabled;

        div()
            .id(self.id)
            .when(self.muted, |el| el.group(BUTTON_GROUP))
            .role(self.role)
            .aria_label(self.name)
            .when(self.selected, |el| el.aria_selected(true))
            .when_some(self.expanded, |el, expanded| el.aria_expanded(expanded))
            .when_some(self.toggled, |el, toggled| {
                el.aria_toggled(if toggled {
                    Toggled::True
                } else {
                    Toggled::False
                })
            })
            .h_flex()
            .map(|el| {
                if self.shrink {
                    el.min_w_0().flex_initial()
                } else {
                    el.flex_none()
                }
            })
            .gap_1()
            .when(self.auto_height, |el| el.min_h(height).py_1())
            .when(!self.auto_height, |el| el.h(height))
            .when(self.square, |el| el.w(height).justify_center())
            .when(self.center_content, |el| el.justify_center())
            .when(!self.square, |el| match self.size {
                ControlSize::Large | ControlSize::Medium => el.px_2(),
                ControlSize::Small | ControlSize::Compact => el.px_1p5(),
            })
            .when(self.full_width, |el| el.w_full())
            .map(|el| match self.split_part {
                None => el.rounded(radius::MD),
                Some(SplitPart::Whole) => el.m(px(-1.)).rounded(radius::MD),
                Some(SplitPart::Action) => el.my(px(-1.)).ml(px(-1.)).rounded_l(radius::MD),
                Some(SplitPart::Menu) => el.my(px(-1.)).mr(px(-1.)).rounded_r(radius::MD),
            })
            // A transparent border reserves the focus ring's space.
            .border_1()
            .border_color(if self.highlighted && !self.disabled {
                focus
            } else {
                s.border.unwrap_or(gpui::transparent_black())
            })
            .bg(bg)
            .text_role(TextRole::Ui)
            .text_color(fg)
            .when_some(self.reveal_group, |el, group| {
                el.opacity(0.)
                    .group_hover(group, |st| st.opacity(1.))
                    .when(!self.disabled, |el| el.focus(|st| st.opacity(1.)))
            })
            .when_some(self.tooltip, |el, (text, shortcut)| {
                el.tooltip(Tooltip::with_shortcut(text, shortcut))
            })
            .when(self.disabled, |el| el.cursor_not_allowed())
            .when(!self.disabled, |el| {
                let (hover, active) = (s.hover, s.active);
                el.when_some(self.focus_handle, |el, handle| el.track_focus(&handle))
                    .tab_index(0)
                    .cursor_pointer()
                    .when(!self.selected, |el| {
                        el.hover(move |st| {
                            let st = st.bg(hover);
                            if muted { st.text_color(hover_fg) } else { st }
                        })
                    })
                    .active(move |st| st.bg(active))
                    .focus_visible(move |st| st.border_color(focus))
                    .when_some(self.on_click, |el, handler| el.on_click(handler))
            })
            // Below the text and icons.
            .when(!self.disabled && crate::phone::touch_sizes(), |el| {
                el.relative()
                    .child(press_tint(radius::MD.to_pixels(window.rem_size())))
            })
            .children(self.children)
    }
}

/// A text button, optionally with a leading icon.
#[derive(IntoElement)]
pub struct Button {
    base: ButtonLike,
    label: SharedString,
    icon: Option<IconName>,
    trailing_icon: Option<IconName>,
    spread: bool,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        let label: SharedString = label.into();
        Self {
            base: ButtonLike::new(id, label.clone()),
            label,
            icon: None,
            trailing_icon: None,
            spread: false,
        }
    }

    /// A tooltip with the button's keyboard shortcut.
    pub fn tooltip(
        mut self,
        text: impl Into<SharedString>,
        shortcut: Option<SharedString>,
    ) -> Self {
        self.base = self.base.tooltip(text, shortcut);
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// E.g. a chevron on a picker trigger.
    pub fn trailing_icon(mut self, icon: IconName) -> Self {
        self.trailing_icon = Some(icon);
        self
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.base = self.base.style(style);
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.base = self.base.size(size);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.base = self.base.selected(selected);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.base = self.base.disabled(disabled);
        self
    }

    pub fn full_width(mut self) -> Self {
        self.base = self.base.full_width().center_content();
        self
    }

    /// Full width with the label at the start and the trailing icon at the
    /// end, as a select trigger.
    pub fn spread(mut self) -> Self {
        self.base = self.base.full_width();
        self.spread = true;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.base = self.base.on_click(handler);
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let solid = self.base.style.is_solid();
        let fg = self.base.foreground(cx);
        let icon_size = match self.base.size {
            ControlSize::Compact => IconSize::XSmall,
            _ => IconSize::Small,
        };
        let icon_color = |icon: IconName| Icon::new(icon).size(icon_size).color(fg);
        self.base
            .when_some(self.icon, |el, icon| el.child(icon_color(icon)))
            .child(
                div()
                    .when(self.spread, |el| el.flex_1().min_w_0().truncate())
                    .when(solid, |el| el.font_weight(FontWeight::MEDIUM))
                    .child(self.label),
            )
            .when_some(self.trailing_icon, |el, icon| {
                el.child(icon_color(icon).size(IconSize::XSmall))
            })
    }
}

/// A square icon-only button. Icons are muted in the ghost style, so the
/// button recedes until needed.
#[derive(IntoElement)]
pub struct IconButton {
    base: ButtonLike,
    icon: IconName,
    icon_size: Option<IconSize>,
}

impl IconButton {
    /// `name` is the accessible name and tooltip; there is no visible label.
    pub fn new(id: impl Into<ElementId>, icon: IconName, name: impl Into<SharedString>) -> Self {
        Self {
            base: ButtonLike::new(id, name).size(ControlSize::Small).square(),
            icon,
            icon_size: None,
        }
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.base = self.base.style(style);
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.base = self.base.size(size);
        self
    }

    pub fn icon_size(mut self, size: IconSize) -> Self {
        self.icon_size = Some(size);
        self
    }

    /// Shows the accessible name as a tooltip, with an optional shortcut.
    pub fn tooltip(mut self, shortcut: Option<SharedString>) -> Self {
        let name = self.base.name.clone();
        self.base = self.base.tooltip(name, shortcut);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.base = self.base.selected(selected);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.base = self.base.disabled(disabled);
        self
    }

    /// See [`ButtonLike::track_focus`].
    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.base = self.base.track_focus(handle);
        self
    }

    /// See [`ButtonLike::visible_on_hover`].
    pub fn visible_on_hover(mut self, group: impl Into<SharedString>) -> Self {
        self.base = self.base.visible_on_hover(group);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.base = self.base.on_click(handler);
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = self.icon_size.unwrap_or(match self.base.size {
            ControlSize::Large => IconSize::Medium,
            ControlSize::Compact => IconSize::XSmall,
            _ => IconSize::Small,
        });
        let color = if self.base.style == ButtonStyle::Ghost
            && !self.base.selected
            && !self.base.disabled
        {
            cx.theme().colors.text.muted
        } else {
            self.base.foreground(cx)
        };
        self.base
            .child(Icon::new(self.icon).size(size).color(color))
    }
}

/// The chevron of a collapsible header: a bare icon, muted, brightening
/// while its `group` is hovered. It draws no button chrome; the header it
/// sits in is the control (clickable, focusable, `aria_expanded`).
#[derive(IntoElement)]
pub struct Disclosure {
    expanded: bool,
    group: Option<SharedString>,
}

impl Disclosure {
    pub fn new(expanded: bool) -> Self {
        Self {
            expanded,
            group: None,
        }
    }

    /// The hover group of the header, which brightens the chevron.
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }
}

impl RenderOnce for Disclosure {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let icon = if self.expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let colors = &cx.theme().colors.text;
        let hover = colors.default;
        gpui::svg()
            .path(icon.path())
            .flex_none()
            .size(IconSize::Medium.rems())
            .text_color(colors.muted)
            .when_some(self.group, |el, group| {
                el.group_hover(group, move |st| st.text_color(hover))
            })
    }
}

/// A 1px divider line in `border.variant`.
#[derive(IntoElement)]
pub struct Divider {
    vertical: bool,
}

impl Divider {
    pub fn horizontal() -> Self {
        Self { vertical: false }
    }

    pub fn vertical() -> Self {
        Self { vertical: true }
    }
}

impl RenderOnce for Divider {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = cx.theme().colors.border.variant;
        let el = div().flex_none().bg(color);
        if self.vertical {
            el.w(px(1.)).h_full()
        } else {
            el.h(px(1.)).w_full()
        }
    }
}
