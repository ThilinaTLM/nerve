//! The editing menu of a [`TextArea`]: undo, clipboard and select all, on a
//! right-click, a long press, Shift+F10 or the Menu key.
//!
//! A right-click leaves the focus in the field, so a field that closes when
//! it loses the focus (renaming a tab) stays open. From the keyboard the menu
//! takes the focus and gives it back when it closes.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, Bounds, Context, Edges, Entity, LongPressEvent, MouseButton,
    MouseDownEvent, Pixels, Point, Role, SharedString, TouchPhase, Window, anchored, deferred, div,
    point, prelude::*, px, rems,
};

use super::{Copy, Cut, OpenMenu, Redo, SelectAll, TextArea, ToggleChip, Undo};
use crate::components::modal::{Cancel, POPOVER_KEY_CONTEXT};
use crate::components::{ContextMenu, MenuEntry};
use crate::icon::IconName;
use crate::phone::{is_phone, touch_sizes, visible};
use crate::platform::{Platform, shortcut_hint};
use crate::style::{Elevation, StyledExt, TextRole};
use crate::text_units::word_range_at;
use crate::touch::{claim, long_press_area};

thread_local! {
    /// Where the open menu is drawn. It may reach past the popover its field
    /// is in, which must not take a click there for one outside.
    static OPEN_AT: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
}

/// Whether `position` is on the open editing menu.
pub(crate) fn menu_contains(position: Point<Pixels>) -> bool {
    OPEN_AT
        .get()
        .is_some_and(|bounds| bounds.contains(&position))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Content {
    Actions,
    /// The browser did not let the page read the clipboard.
    PasteRefused,
}

pub(super) struct Menu {
    at: Point<Pixels>,
    content: Content,
    /// Opened from the keyboard: the menu has the focus.
    takes_focus: bool,
}

impl Drop for Menu {
    fn drop(&mut self) {
        OPEN_AT.set(None);
    }
}

/// Entries that the owner of a field adds after Select all, for its text at the time.
pub type OwnerEntries = Rc<dyn Fn(&TextArea) -> Vec<MenuEntry>>;

/// Which commands of the menu can be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Available {
    pub undo: bool,
    pub redo: bool,
    pub cut: bool,
    pub copy: bool,
    pub paste: bool,
    pub select_all: bool,
}

/// Opens a field's editing menu on a right-click or long press; for the field
/// and for the box around it, whose padding belongs to it.
pub trait EditingMenu: InteractiveElement + ParentElement + Sized {
    fn editing_menu(self, input: &Entity<TextArea>) -> Self {
        let on_mouse = input.downgrade();
        let on_touch = input.downgrade();
        self.on_mouse_down(MouseButton::Right, move |event, window, cx| {
            let _ = on_mouse.update(cx, |input, cx| input.on_right_click(event, window, cx));
        })
        .child(long_press_area(move |event, hovered, window, cx| {
            let _ = on_touch.update(cx, |input, cx| {
                input.on_long_press(event, hovered, window, cx)
            });
        }))
    }
}

impl<T: InteractiveElement + ParentElement> EditingMenu for T {}

impl TextArea {
    /// Adds the owner's entries to the editing menu.
    pub fn set_menu_entries(&mut self, entries: OwnerEntries) {
        self.menu_entries = Some(entries);
    }

    pub(super) fn available(&self) -> Available {
        let editable = !self.disabled;
        let copy = !self.selected_range.is_empty() && !self.masked;
        Available {
            undo: editable && !self.undo_stack.is_empty(),
            redo: editable && !self.redo_stack.is_empty(),
            cut: editable && copy,
            copy,
            paste: editable,
            select_all: !self.content.is_empty(),
        }
    }

    /// Keeps the selection when the click is inside it, else moves the caret.
    pub(super) fn on_right_click(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        window.prevent_default();
        cx.stop_propagation();
        self.is_selecting = false;
        self.goal_x = None;
        let offset = self.offset_for_mouse(event.position);
        let selected = &self.selected_range;
        let inside = !selected.is_empty() && selected.start <= offset && offset <= selected.end;
        if !inside {
            self.move_to(offset, cx);
        }
        self.show_menu(event.position, Content::Actions, false, cx);
    }

    /// Selects the word under the finger, extends the selection by words while
    /// it moves, and opens the menu when it lifts.
    fn on_long_press(
        &mut self,
        event: &LongPressEvent,
        hovered: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.phase == TouchPhase::Started {
            self.long_press = None;
            if !hovered {
                return;
            }
            window.focus(&self.focus_handle, cx);
        } else if self.long_press.is_none() {
            return;
        }
        claim(window, cx);
        if matches!(event.phase, TouchPhase::Started | TouchPhase::Moved) {
            let offset = self.offset_for_mouse(event.position);
            let word = self.snap_out(word_range_at(&self.content, offset));
            let origin = self.long_press.get_or_insert_with(|| word.clone());
            self.selection_reversed = word.start < origin.start;
            self.selected_range = word.start.min(origin.start)..word.end.max(origin.end);
            self.menu = None;
            self.goal_x = None;
            self.coalesce_typing = false;
            self.report_cursor(cx);
            cx.notify();
        } else {
            self.long_press = None;
            if event.phase == TouchPhase::Ended {
                self.show_menu(event.position, Content::Actions, false, cx);
            }
        }
    }

    /// Below the caret, for the keyboard.
    pub(super) fn open_menu(&mut self, _: &OpenMenu, _: &mut Window, cx: &mut Context<Self>) {
        let at = self
            .caret_bounds()
            .map_or_else(Point::default, |b| b.bottom_left() + point(px(0.), px(4.)));
        self.show_menu(at, Content::Actions, true, cx);
    }

    fn show_menu(
        &mut self,
        at: Point<Pixels>,
        content: Content,
        takes_focus: bool,
        cx: &mut Context<Self>,
    ) {
        // Dropping the previous one forgets its bounds.
        self.menu = None;
        self.menu = Some(Menu {
            at,
            content,
            takes_focus,
        });
        cx.notify();
    }

    /// Returns whether a menu was open.
    pub(super) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // A chosen command may have closed the menu already by moving the
        // caret; the focus still has to go back.
        let open = self.menu.take().is_some();
        if self.menu_focus.contains_focused(window, cx) {
            window.focus(&self.focus_handle, cx);
        }
        if open {
            cx.notify();
        }
        open
    }

    /// Paste from the menu. A browser only lets a page read the clipboard
    /// from a click, and answers later; elsewhere this is a plain paste.
    fn paste_from_menu(&mut self, cx: &mut Context<Self>) {
        let at = self.menu.as_ref().map(|m| m.at).unwrap_or_default();
        let read = cx.read_from_clipboard_async();
        cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Some(item)) => this.paste_item(item, cx),
                Ok(None) => {}
                Err(_) => this.show_menu(at, Content::PasteRefused, false, cx),
            });
        })
        .detach();
    }

    fn menu_entries(&self, cx: &Context<Self>) -> Vec<MenuEntry> {
        type Run = fn(&mut TextArea, &mut Window, &mut Context<TextArea>);
        let can = self.available();
        let editable = !self.disabled;
        let this = cx.entity().downgrade();
        let entry = |label: &'static str, icon, hint: SharedString, enabled: bool, run: Run| {
            let this = this.clone();
            MenuEntry::item(label, move |window, cx| {
                let _ = this.update(cx, |this, cx| run(this, window, cx));
            })
            .icon(icon)
            .shortcut(hint)
            .disabled(!enabled)
        };
        let redo_hint = if Platform::current().is_mac() {
            "⇧⌘Z".into()
        } else {
            shortcut_hint("Y")
        };
        let mut entries = vec![
            entry(
                "Undo",
                IconName::Undo2,
                shortcut_hint("Z"),
                can.undo,
                |t, w, cx| t.undo(&Undo, w, cx),
            ),
            entry("Redo", IconName::Redo2, redo_hint, can.redo, |t, w, cx| {
                t.redo(&Redo, w, cx)
            }),
            MenuEntry::Separator,
            entry(
                "Cut",
                IconName::Scissors,
                shortcut_hint("X"),
                can.cut,
                |t, w, cx| t.cut(&Cut, w, cx),
            ),
            entry(
                "Copy",
                IconName::Copy,
                shortcut_hint("C"),
                can.copy,
                |t, w, cx| t.copy(&Copy, w, cx),
            ),
            entry(
                "Paste",
                IconName::ClipboardPaste,
                shortcut_hint("V"),
                can.paste,
                |t, _, cx| t.paste_from_menu(cx),
            ),
            MenuEntry::Separator,
            entry(
                "Select all",
                IconName::TextSelect,
                shortcut_hint("A"),
                can.select_all,
                |t, w, cx| t.select_all(&SelectAll, w, cx),
            ),
        ];
        let chip = match (self.chip_at_caret(), self.mention_at_caret()) {
            (Some(_), _) if self.chips_as_text => Some("Edit as text"),
            (None, Some(_)) => Some("Show as chip"),
            _ => None,
        };
        if chip.is_some() || self.menu_entries.is_some() {
            entries.push(MenuEntry::Separator);
        }
        if let Some(label) = chip {
            entries.push(entry(
                label,
                IconName::AtSign,
                "F2".into(),
                editable,
                |t, w, cx| t.toggle_chip(&ToggleChip, w, cx),
            ));
        }
        if let Some(owner) = &self.menu_entries {
            entries.extend(owner(self));
        }
        if touch_sizes() {
            // Undo, Redo and the separators do not fit above a keyboard.
            entries.drain(..3);
            entries.retain(|entry| !matches!(entry, MenuEntry::Separator));
        }
        entries
    }

    /// The open menu. It is drawn outside the field's key context, so the
    /// arrow keys and Enter reach the menu and not the text.
    pub(super) fn render_menu(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let this = cx.entity().downgrade();
        if is_phone(window) {
            let this = this.clone();
            let close = move |window: &mut Window, cx: &mut gpui::App| {
                let _ = this.update(cx, |this, cx| this.close_menu(window, cx));
            };
            crate::phone::register("text-area-menu-as-sheet", close, window, cx);
        }
        let content = match menu.content {
            Content::Actions => {
                let list = ContextMenu::new("text-area-menu", self.menu_entries(cx))
                    .compact()
                    .aria_label("Editing")
                    .on_dismiss(move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.close_menu(window, cx));
                    });
                if menu.takes_focus {
                    list.focus_first().into_any_element()
                } else {
                    list.into_any_element()
                }
            }
            Content::PasteRefused => div()
                .id("paste-refused")
                .role(Role::Alert)
                .elevation(Elevation::Elevated, cx)
                .occlude()
                .max_w(rems(18.))
                .px_2p5()
                .py_1p5()
                .text_role(TextRole::Ui)
                .child(format!(
                    "The browser did not allow reading the clipboard. Press {} to paste.",
                    shortcut_hint("V")
                ))
                .into_any_element(),
        };
        let surface = div()
            .track_focus(&self.menu_focus)
            .key_context(POPOVER_KEY_CONTEXT)
            .cursor_default()
            // A click must not take the focus from the field.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                this.close_menu(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                this.close_menu(window, cx);
            }))
            .on_children_prepainted(|bounds, _, _| OPEN_AT.set(bounds.first().copied()))
            .child(content);
        // On a phone it opens away from the keyboard and the finger.
        let phone = is_phone(window);
        let low = phone && menu.at.y > visible(window).center().y;
        let gap = if phone { px(20.) } else { px(0.) };
        Some(
            deferred(
                anchored()
                    .position(menu.at)
                    .when(phone, |el| {
                        if low {
                            el.anchor(Anchor::BottomLeft).offset(point(px(0.), -gap))
                        } else {
                            el.offset(point(px(0.), gap))
                        }
                    })
                    .snap_to_window_with_margin(Edges::all(px(8.)))
                    .child(surface),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}
