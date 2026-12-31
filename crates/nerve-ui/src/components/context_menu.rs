use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder, rems,
};

use crate::components::{ButtonLike, ButtonStyle};
use crate::icon::{Icon, IconName};
use crate::label::{Label, TextColor};
use crate::style::{ControlSize, Elevation, IconSize, StyledExt, TextRole};

/// The least height of an item's content in a phone's sheet, where items are
/// cards to tap.
const SHEET_ROW: gpui::Rems = rems(2.5);
const SHEET_TILE: gpui::Rems = rems(3.75);
const SHEET_RADIUS: gpui::Pixels = gpui::px(8.);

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

/// How a phone's sheet shows an item. Elsewhere all are rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OnPhone {
    /// Part of the card that the items between two separators share.
    #[default]
    Row,
    Tile,
    Card {
        detail: SharedString,
        note: SharedString,
    },
    Pinned,
}

/// A sheet's cards, in the order they are drawn.
struct SheetCards {
    line: gpui::Hsla,
    surface: gpui::Hsla,
    group: Vec<AnyElement>,
    tiles: Vec<AnyElement>,
    /// Where the row of tiles goes: at the first one.
    tiles_at: usize,
    blocks: Vec<AnyElement>,
    /// Set apart at the end, so that they are not hit by accident.
    destructive: Vec<AnyElement>,
    pinned: Vec<AnyElement>,
}

impl SheetCards {
    fn new(cx: &App) -> Self {
        let c = &crate::ActiveTheme::theme(cx).colors;
        Self {
            line: c.border.variant,
            surface: c.surface.card,
            group: Vec::new(),
            tiles: Vec::new(),
            tiles_at: 0,
            blocks: Vec::new(),
            destructive: Vec::new(),
            pinned: Vec::new(),
        }
    }

    fn frame(&self) -> gpui::Div {
        div()
            .flex_none()
            .w_full()
            .rounded(SHEET_RADIUS)
            .border_1()
            .border_color(self.line)
            .bg(self.surface)
    }

    fn end_group(&mut self) {
        let rows = std::mem::take(&mut self.group);
        if rows.is_empty() {
            return;
        }
        let line = self.line;
        let rows = rows.into_iter().enumerate().map(|(ix, row)| {
            div()
                .w_full()
                .when(ix > 0, |el| el.border_t_1().border_color(line))
                .child(row)
        });
        let card = self.frame().v_flex().children(rows).mb(rems(0.375));
        self.blocks.push(card.into_any_element());
    }

    fn header(&mut self, label: SharedString) {
        self.end_group();
        let first = self.blocks.is_empty() && self.tiles.is_empty();
        let label = if first {
            div()
                .pb_1p5()
                .child(Label::new(label).role(TextRole::Heading).truncate())
        } else {
            div().pt_1().child(
                Label::new(label)
                    .role(TextRole::Caption)
                    .color(TextColor::Muted),
            )
        };
        self.blocks.push(label.flex_none().into_any_element());
    }

    fn item(&mut self, row: AnyElement, place: OnPhone, destructive: bool) {
        match place {
            OnPhone::Row => {
                if destructive {
                    self.destructive.push(row);
                } else {
                    self.group.push(row);
                }
            }
            OnPhone::Tile => {
                if self.tiles.is_empty() {
                    self.end_group();
                    self.tiles_at = self.blocks.len();
                }
                let tile = self.frame().flex_1().min_w_0().child(row);
                self.tiles.push(tile.into_any_element());
            }
            OnPhone::Card { .. } => {
                self.end_group();
                self.blocks.push(self.frame().child(row).into_any_element());
            }
            OnPhone::Pinned => self.pinned.push(self.frame().child(row).into_any_element()),
        }
    }

    /// The scrolling part, and what stays below it.
    fn finish(mut self) -> (Vec<AnyElement>, Option<AnyElement>) {
        self.end_group();
        self.group = std::mem::take(&mut self.destructive);
        self.end_group();
        if !self.tiles.is_empty() {
            let tiles = div().h_flex().flex_none().w_full().gap_2().mb(rems(0.375));
            let tiles = tiles.children(self.tiles).into_any_element();
            self.blocks.insert(self.tiles_at, tiles);
        }
        let pinned = (!self.pinned.is_empty()).then(|| {
            div()
                .v_flex()
                .px_4()
                .pt_2()
                .gap_1p5()
                .children(self.pinned)
                .into_any_element()
        });
        (self.blocks, pinned)
    }
}

pub enum MenuEntry {
    Item {
        label: SharedString,
        icon: Option<IconName>,
        /// Drawn in place of `icon`.
        leading: Option<AnyElement>,
        phone: OnPhone,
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
            phone: OnPhone::Row,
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

    fn on_phone(mut self, place: OnPhone) -> Self {
        if let MenuEntry::Item { phone, .. } = &mut self {
            *phone = place;
        }
        self
    }

    /// In a phone's sheet, one of the few most used actions: a tile beside
    /// the others at the top.
    pub fn tile(self) -> Self {
        self.on_phone(OnPhone::Tile)
    }

    /// In a phone's sheet, a card of its own that looks like the things the
    /// menu lists, with a line of detail and a note at its end.
    pub fn card(self, detail: impl Into<SharedString>, note: impl Into<SharedString>) -> Self {
        self.on_phone(OnPhone::Card {
            detail: detail.into(),
            note: note.into(),
        })
    }

    /// In a phone's sheet, stays below the list while that scrolls.
    pub fn pinned(self) -> Self {
        self.on_phone(OnPhone::Pinned)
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
        let mut cards = SheetCards::new(cx);
        let rows: Vec<AnyElement> = self
            .entries
            .into_iter()
            .enumerate()
            .filter_map(|(ix, entry)| match entry {
                MenuEntry::Separator if as_sheet => {
                    cards.end_group();
                    None
                }
                MenuEntry::Header(label) if as_sheet => {
                    cards.header(label);
                    None
                }
                MenuEntry::Separator => Some(
                    div()
                        .my_1()
                        .mx_neg_1()
                        .h(gpui::px(1.))
                        .bg(gpui::transparent_black())
                        .border_t_1()
                        .border_color(colors.border.variant)
                        .into_any_element(),
                ),
                MenuEntry::Header(label) => Some(
                    div()
                        .px_2()
                        .pt_1()
                        .pb_0p5()
                        .child(
                            Label::new(label)
                                .role(TextRole::Caption)
                                .color(TextColor::Muted),
                        )
                        .into_any_element(),
                ),
                MenuEntry::Item {
                    phone,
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
                                .size(match phone {
                                    OnPhone::Tile if as_sheet => IconSize::Large,
                                    _ => IconSize::Small,
                                })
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
                        let (handler, dismiss) = (handler.clone(), dismiss.clone());
                        let run = move |window: &mut Window, cx: &mut App| {
                            handler(window, cx);
                            if let Some(dismiss) = &dismiss {
                                dismiss(window, cx);
                            }
                        };
                        if as_sheet {
                            crate::phone::leave_sheet(run, window, cx);
                        } else {
                            run(window, cx);
                        }
                    })
                    .child(if as_sheet {
                        sheet_item(label, glyph, color, &phone)
                    } else {
                        div()
                            .h_flex()
                            .w_full()
                            .gap_2()
                            .children(glyph)
                            .child(Label::new(label).color(color))
                            .when_some(
                                shortcut.filter(|_| !crate::phone::touch_sizes()),
                                |el, hint| {
                                    el.child(div().flex_1().min_w(rems(1.))).child(
                                        Label::new(hint)
                                            .role(TextRole::Caption)
                                            .color(TextColor::Muted),
                                    )
                                },
                            )
                    });
                    if as_sheet {
                        cards.item(row.into_any_element(), phone, destructive);
                        None
                    } else {
                        Some(row.into_any_element())
                    }
                }
            })
            .collect();
        let (rows, pinned) = if as_sheet {
            cards.finish()
        } else {
            (rows, None)
        };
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
        crate::phone::sheet(sheet_id, None, menu, pinned, close, window, cx)
    }
}

/// What an item shows in a phone's sheet.
fn sheet_item(
    label: SharedString,
    glyph: Option<AnyElement>,
    color: TextColor,
    place: &OnPhone,
) -> gpui::Div {
    let muted = |text: &SharedString| {
        Label::new(text.clone())
            .role(TextRole::Caption)
            .color(TextColor::Muted)
    };
    if *place == OnPhone::Tile {
        return div()
            .v_flex()
            .w_full()
            .min_h(SHEET_TILE)
            .items_center()
            .justify_center()
            .gap_1()
            .children(glyph)
            .child(Label::new(label).role(TextRole::Caption).color(color));
    }
    let name = Label::new(label).color(color).truncate();
    let row = div()
        .h_flex()
        .w_full()
        .min_h(SHEET_ROW)
        .gap_3()
        .children(glyph);
    let OnPhone::Card { detail, note } = place else {
        return row.child(div().flex_1().min_w_0().child(name));
    };
    row.child(
        div()
            .v_flex()
            .flex_1()
            .min_w_0()
            .child(name.weight(FontWeight::MEDIUM))
            .child(muted(detail).truncate()),
    )
    .child(div().flex_none().child(muted(note)))
}

#[cfg(test)]
#[path = "tests/context_menu.rs"]
mod tests;
