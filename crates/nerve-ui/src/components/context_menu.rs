use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder, rems,
};

use crate::components::{ButtonLike, ButtonStyle};
use crate::icon::{Icon, IconName};
use crate::label::{Label, TextColor};
use crate::style::{ControlSize, Elevation, IconSize, StyledExt, TextRole, radius};

/// The least height of an item's content in a phone's sheet, where items are
/// cards to tap.
const SHEET_ROW: gpui::Rems = rems(2.5);

type MenuHandler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// A menu item's selected state: a checkbox (independent toggles) or a radio
/// option (one choice of a group). Both draw the design system's check glyph
/// in the leading slot and tint the selected row, as pickers do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuCheck {
    Checkbox(bool),
    Radio(bool),
}

impl MenuCheck {
    pub fn is_checked(self) -> bool {
        match self {
            MenuCheck::Checkbox(checked) | MenuCheck::Radio(checked) => checked,
        }
    }
}

pub enum MenuEntry {
    Item {
        label: SharedString,
        icon: Option<IconName>,
        /// Drawn in place of `icon`.
        leading: Option<AnyElement>,
        check: Option<MenuCheck>,
        disabled: bool,
        destructive: bool,
        /// A key hint shown at the end of the row (not bound by the menu).
        shortcut: Option<SharedString>,
        handler: MenuHandler,
    },
    Header(SharedString),
    Separator,
}

impl MenuEntry {
    pub fn item(
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        MenuEntry::Item {
            label: label.into(),
            icon: None,
            leading: None,
            check: None,
            disabled: false,
            destructive: false,
            shortcut: None,
            handler: Rc::new(handler),
        }
    }

    pub fn icon(mut self, name: IconName) -> Self {
        if let MenuEntry::Item { icon, .. } = &mut self {
            *icon = Some(name);
        }
        self
    }

    /// Shows an element before the label, such as a project's logo.
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        if let MenuEntry::Item { leading, .. } = &mut self {
            *leading = Some(element.into_any_element());
        }
        self
    }

    /// Marks the item as a checkbox, drawn with a check circle and the
    /// selected row tint.
    pub fn checked(mut self, checked: bool) -> Self {
        if let MenuEntry::Item { check, .. } = &mut self {
            *check = Some(MenuCheck::Checkbox(checked));
        }
        self
    }

    /// Marks the item as one option of a radio group.
    pub fn radio(mut self, selected: bool) -> Self {
        if let MenuEntry::Item { check, .. } = &mut self {
            *check = Some(MenuCheck::Radio(selected));
        }
        self
    }

    pub fn disabled(mut self, value: bool) -> Self {
        if let MenuEntry::Item { disabled, .. } = &mut self {
            *disabled = value;
        }
        self
    }

    pub fn shortcut(mut self, hint: impl Into<SharedString>) -> Self {
        if let MenuEntry::Item { shortcut, .. } = &mut self {
            *shortcut = Some(hint.into());
        }
        self
    }

    pub fn destructive(mut self) -> Self {
        if let MenuEntry::Item { destructive, .. } = &mut self {
            *destructive = true;
        }
        self
    }
}

/// The body of a context menu or dropdown: an elevated list of items,
/// headers and separators. The owner positions it (`anchored`) and decides
/// when it closes; `on_dismiss` runs after any item is chosen.
#[derive(IntoElement)]
pub struct ContextMenu {
    id: SharedString,
    name: SharedString,
    entries: Vec<MenuEntry>,
    on_dismiss: Option<MenuHandler>,
    focus_first: bool,
    compact: bool,
}

/// The items' focus handles, kept while the menu is shown.
struct MenuFocus {
    items: Vec<FocusHandle>,
    focused_first: bool,
}

/// Where Up/Down/Home/End move focus among `len` items from `current`.
fn menu_step(key: &str, current: Option<usize>, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match (key, current) {
        ("home", _) | ("down", None) => 0,
        ("end", _) | ("up", None) => len - 1,
        ("down", Some(ix)) => (ix + 1) % len,
        ("up", Some(ix)) => (ix + len - 1) % len,
        _ => return None,
    })
}

impl ContextMenu {
    pub fn new(id: impl Into<SharedString>, entries: Vec<MenuEntry>) -> Self {
        Self {
            id: id.into(),
            name: "Actions".into(),
            entries,
            on_dismiss: None,
            focus_first: false,
            compact: false,
        }
    }

    /// Stays a menu at its position on a phone, where others are sheets.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// The menu's accessible name.
    pub fn aria_label(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    /// Moves focus to the first enabled item when the menu opens, for menus
    /// whose owner gives focus back when they close.
    pub fn focus_first(mut self) -> Self {
        self.focus_first = true;
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ContextMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let dismiss = self.on_dismiss;
        let sheet_dismiss = dismiss.clone();
        // One handle per enabled item: Up/Down move between them.
        let enabled = self
            .entries
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    MenuEntry::Item {
                        disabled: false,
                        ..
                    }
                )
            })
            .count();
        let state = window.use_keyed_state(
            ElementId::Name(format!("{}:focus", self.id).into()),
            cx,
            |_, _| MenuFocus {
                items: Vec::new(),
                focused_first: false,
            },
        );
        let handles = state.update(cx, |state, cx| {
            state
                .items
                .resize_with(enabled, || cx.focus_handle().tab_stop(true));
            state.items.clone()
        });
        let first = state.update(cx, |state, _| {
            let first = self.focus_first && !state.focused_first;
            state.focused_first = true;
            first
        });
        if first && let Some(handle) = handles.first().cloned() {
            window.defer(cx, move |window, cx| window.focus(&handle, cx));
        }
        let as_sheet = !self.compact && crate::phone::is_phone(window);
        let colors = crate::ActiveTheme::theme(cx).colors.clone();
        let mut next_handle = handles.iter().cloned();
        let rows: Vec<AnyElement> = self
            .entries
            .into_iter()
            .enumerate()
            .map(|(ix, entry)| match entry {
                // The cards stand apart already; a group stands further apart.
                MenuEntry::Separator if as_sheet => div().h_1().flex_none().into_any_element(),
                MenuEntry::Separator => div()
                    .my_1()
                    .mx_neg_1()
                    .h(gpui::px(1.))
                    .bg(gpui::transparent_black())
                    .border_t_1()
                    .border_color(colors.border.variant)
                    .into_any_element(),
                MenuEntry::Header(label) => div()
                    .px_2()
                    .pt_1()
                    .pb_0p5()
                    .child(
                        Label::new(label)
                            .role(TextRole::Caption)
                            .color(TextColor::Muted),
                    )
                    .into_any_element(),
                MenuEntry::Item {
                    label,
                    icon,
                    leading,
                    check,
                    disabled,
                    destructive,
                    shortcut,
                    handler,
                } => {
                    let dismiss = dismiss.clone();
                    let color = if disabled {
                        TextColor::Disabled
                    } else if destructive {
                        TextColor::Status(crate::Tone::Destructive)
                    } else {
                        TextColor::Default
                    };
                    let handle = (!disabled).then(|| next_handle.next()).flatten();
                    let role = match check {
                        Some(MenuCheck::Checkbox(_)) => Role::MenuItemCheckBox,
                        Some(MenuCheck::Radio(_)) => Role::MenuItemRadio,
                        None => Role::MenuItem,
                    };
                    let is_checked = check.map(MenuCheck::is_checked);
                    let glyph = match (check, icon) {
                        (Some(check), _) => {
                            let (icon, color) = match (check.is_checked(), disabled) {
                                (true, false) => (IconName::CircleCheck, TextColor::Accent),
                                (true, true) => (IconName::CircleCheck, TextColor::Disabled),
                                (false, true) => (IconName::Circle, TextColor::Disabled),
                                (false, false) => (IconName::Circle, TextColor::Muted),
                            };
                            Some(
                                Icon::new(icon)
                                    .size(IconSize::Medium)
                                    .color(color)
                                    .into_any_element(),
                            )
                        }
                        (None, Some(icon)) => Some(
                            Icon::new(icon)
                                .size(IconSize::Small)
                                .color(if destructive || disabled {
                                    color
                                } else {
                                    TextColor::Muted
                                })
                                .into_any_element(),
                        ),
                        (None, None) => None,
                    };
                    let glyph = leading.or(glyph);
                    let row = ButtonLike::new(
                        SharedString::from(format!("{}-{ix}", self.id)),
                        label.clone(),
                    )
                    .when_some(handle, |b, handle| b.track_focus(&handle))
                    .role(role)
                    .size(ControlSize::Medium)
                    .when(destructive, |b| b.style(ButtonStyle::GhostDestructive))
                    .selected(is_checked.unwrap_or(false) && !disabled)
                    .when_some(is_checked, |b, checked| b.toggled(checked))
                    .full_width()
                    .when(as_sheet, |b| b.auto_height())
                    .disabled(disabled)
                    .on_click(move |_, window, cx| {
                        handler(window, cx);
                        if let Some(dismiss) = &dismiss {
                            dismiss(window, cx);
                        }
                    })
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .map(|el| {
                                if as_sheet {
                                    el.min_h(SHEET_ROW).gap_3()
                                } else {
                                    el.gap_2()
                                }
                            })
                            .children(glyph)
                            .child(
                                Label::new(label)
                                    .color(color)
                                    .when(as_sheet, |l| l.weight(FontWeight::MEDIUM)),
                            )
                            .when_some(
                                shortcut.filter(|_| !crate::phone::touch_sizes()),
                                |el, hint| {
                                    el.child(div().flex_1().min_w(rems(1.))).child(
                                        Label::new(hint)
                                            .role(TextRole::Caption)
                                            .color(TextColor::Muted),
                                    )
                                },
                            ),
                    );
                    if !as_sheet {
                        return row.into_any_element();
                    }
                    // A card, which shows where to tap.
                    div()
                        .flex_none()
                        .w_full()
                        .rounded(radius::MD)
                        .border_1()
                        .border_color(colors.border.variant)
                        .bg(colors.surface.editor)
                        .child(row)
                        .into_any_element()
                }
            })
            .collect();
        let sheet_id = self.id.clone();
        let menu = div()
            .id(self.id)
            .role(Role::Menu)
            .aria_label(self.name)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let current = handles.iter().position(|h| h.is_focused(window));
                if let Some(ix) = menu_step(&event.keystroke.key, current, handles.len()) {
                    window.focus(&handles[ix], cx);
                    cx.stop_propagation();
                }
            })
            .when(!as_sheet, |el| {
                el.elevation(Elevation::Elevated, cx)
                    .min_w(rems(13.))
                    // In a sheet this would keep the sheet from scrolling.
                    .occlude()
            })
            .map(|el| {
                if as_sheet {
                    el.px_4().gap_1p5()
                } else {
                    el.p_1()
                }
            })
            .v_flex()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(rows);
        if !as_sheet {
            return menu.into_any_element();
        }
        let close = move |window: &mut Window, cx: &mut App| {
            if let Some(dismiss) = &sheet_dismiss {
                dismiss(window, cx);
            }
        };
        crate::phone::sheet(sheet_id, None, menu, close, window, cx)
    }
}

#[cfg(test)]
#[path = "tests/context_menu.rs"]
mod tests;
