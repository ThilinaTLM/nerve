//! The log view's context menu: Copy selection, Copy line, Copy command,
//! Copy loaded output, Select all, Wrap lines, and — on a link — Open link
//! and Copy link. What was
//! right-clicked ([`Target`]) and the view's state decide the items;
//! [`menu_model`] is pure and this file also holds the open menu and runs
//! the chosen [`MenuAction`].

use gpui::{
    AnyElement, App, ClipboardItem, Context, FocusHandle, InteractiveElement, IntoElement,
    MouseDownEvent, ParentElement, Pixels, Point, Window, anchored, deferred, div, px,
};
use nerve_ui::components::{ContextMenu, MenuEntry};
use nerve_ui::prelude::*;

use super::LogView;
use crate::actions::Dismiss;

// --- model -------------------------------------------------------------------

/// What was right-clicked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Empty space, a note or the command: only the output-wide actions.
    Background,
    /// A log line; `link` is the URL under the pointer, if any.
    Line { text: String, link: Option<String> },
}

/// What the menu can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuAction {
    CopySelection,
    CopyLine(String),
    CopyCommand(String),
    CopyLoaded,
    OpenLink(String),
    CopyLink(String),
    SelectAll,
    ToggleWrap,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub label: &'static str,
    pub icon: IconName,
    pub action: MenuAction,
    pub disabled: bool,
    pub shortcut: Option<&'static str>,
    /// The state of an item that is switched on and off.
    pub checked: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuLine {
    Item(MenuItem),
    Separator,
}

/// The view's state the menu depends on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuContext {
    /// The command that wrote the output, when known.
    pub command: Option<String>,
    pub has_selection: bool,
    pub has_output: bool,
    /// Long lines wrap.
    pub wrap: bool,
    /// The platform's shortcuts use ⌘ rather than Ctrl.
    pub mac: bool,
}

fn item(
    label: &'static str,
    icon: IconName,
    action: MenuAction,
    disabled: bool,
    shortcut: Option<&'static str>,
) -> MenuLine {
    MenuLine::Item(MenuItem {
        label,
        icon,
        action,
        disabled,
        shortcut,
        checked: None,
    })
}

/// The menu for `target` and the view's state.
pub fn menu_model(target: &Target, ctx: MenuContext) -> Vec<MenuLine> {
    let mut lines = Vec::new();

    if let Target::Line {
        link: Some(url), ..
    } = target
    {
        lines.push(item(
            "Open link",
            IconName::ExternalLink,
            MenuAction::OpenLink(url.clone()),
            false,
            None,
        ));
        lines.push(item(
            "Copy link",
            IconName::Link,
            MenuAction::CopyLink(url.clone()),
            false,
            None,
        ));
        lines.push(MenuLine::Separator);
    }

    lines.push(item(
        "Copy selection",
        IconName::Clipboard,
        MenuAction::CopySelection,
        !ctx.has_selection,
        Some(if ctx.mac { "⌘C" } else { "Ctrl+C" }),
    ));
    if let Target::Line { text, .. } = target {
        lines.push(item(
            "Copy line",
            IconName::Copy,
            MenuAction::CopyLine(text.clone()),
            false,
            None,
        ));
    }
    let has_command = ctx.command.is_some();
    if let Some(command) = ctx.command {
        lines.push(item(
            "Copy command",
            IconName::Copy,
            MenuAction::CopyCommand(command),
            false,
            None,
        ));
    }
    lines.push(item(
        "Copy loaded output",
        IconName::Copy,
        MenuAction::CopyLoaded,
        !ctx.has_output,
        None,
    ));
    lines.push(item(
        "Select all",
        IconName::TextSelect,
        MenuAction::SelectAll,
        !ctx.has_output && !has_command,
        Some(if ctx.mac { "⌘A" } else { "Ctrl+A" }),
    ));
    lines.push(MenuLine::Separator);
    lines.push(MenuLine::Item(MenuItem {
        label: "Wrap lines",
        icon: IconName::Menu,
        action: MenuAction::ToggleWrap,
        disabled: false,
        shortcut: None,
        checked: Some(ctx.wrap),
    }));
    lines
}

// --- view ----------------------------------------------------------------------

/// The open menu of a log view.
pub struct MenuState {
    open: Option<Open>,
    focus: FocusHandle,
    /// What had focus when the menu opened, to give it back.
    previous: Option<FocusHandle>,
}

struct Open {
    lines: Vec<MenuLine>,
    position: Point<Pixels>,
}

impl MenuState {
    pub fn new(cx: &mut App) -> Self {
        Self {
            open: None,
            focus: cx.focus_handle(),
            previous: None,
        }
    }
}

impl LogView {
    /// Opens the menu at `position` for what was right-clicked there.
    pub(super) fn open_menu_at(
        &mut self,
        position: Point<Pixels>,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ctx = MenuContext {
            has_selection: self.selected_text(cx).is_some(),
            has_output: !self.logs.read(cx).state().is_empty(),
            command: (!self.command_text().is_empty()).then(|| self.command_text().to_string()),
            wrap: self.wrap,
            mac: cfg!(target_os = "macos"),
        };
        let lines = menu_model(&target, ctx);
        self.menu.open = Some(Open { lines, position });
        if !self.menu.focus.contains_focused(window, cx) {
            self.menu.previous = window.focused(cx);
        }
        window.focus(&self.menu.focus, cx);
        cx.notify();
    }

    pub(super) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.open.take().is_some() {
            let previous = self.menu.previous.take();
            if self.menu.focus.contains_focused(window, cx) || window.focused(cx).is_none() {
                window.focus(previous.as_ref().unwrap_or(&self.focus), cx);
            }
            cx.notify();
        }
    }

    fn perform_menu_action(&mut self, action: MenuAction, cx: &mut Context<Self>) {
        match action {
            MenuAction::CopySelection => {
                if let Some(text) = self.selected_text(cx) {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }
            MenuAction::CopyLine(text)
            | MenuAction::CopyCommand(text)
            | MenuAction::CopyLink(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            MenuAction::CopyLoaded => {
                let text = self.loaded_text(cx);
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }
            MenuAction::OpenLink(url) => cx.open_url(&url),
            MenuAction::SelectAll => self.select_all(cx),
            MenuAction::ToggleWrap => self.toggle_wrap(cx),
        }
    }

    /// The open menu, anchored at the pointer.
    pub(super) fn menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.menu.open.as_ref()?;
        let view = cx.weak_entity();
        let entries = open
            .lines
            .iter()
            .map(|line| match line {
                MenuLine::Separator => MenuEntry::Separator,
                MenuLine::Item(item) => {
                    let action = item.action.clone();
                    let view = view.clone();
                    let mut entry = MenuEntry::item(item.label, move |_, cx| {
                        let action = action.clone();
                        let _ = view.update(cx, |view, cx| view.perform_menu_action(action, cx));
                    })
                    .icon(item.icon)
                    .disabled(item.disabled);
                    if let Some(shortcut) = item.shortcut {
                        entry = entry.shortcut(shortcut);
                    }
                    if let Some(checked) = item.checked {
                        entry = entry.checked(checked);
                    }
                    entry
                }
            })
            .collect();
        Some(
            deferred(
                anchored()
                    .position(open.position)
                    .snap_to_window_with_margin(gpui::Edges::all(px(8.)))
                    .child(
                        div()
                            .track_focus(&self.menu.focus)
                            .on_action(cx.listener(|view, _: &Dismiss, window, cx| {
                                view.close_menu(window, cx)
                            }))
                            .on_mouse_down_out(cx.listener(
                                |view, _: &MouseDownEvent, window, cx| view.close_menu(window, cx),
                            ))
                            .child(
                                ContextMenu::new("log-menu", entries)
                                    .aria_label("Output actions")
                                    .focus_first()
                                    .on_dismiss(move |window, cx| {
                                        view.update(cx, |view, cx| view.close_menu(window, cx))
                                            .ok();
                                    }),
                            ),
                    ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

/// Right-click in the log body: what was under the pointer? A line and its
/// link, when the pointer is on a painted line; otherwise the background.
pub(super) fn target_at(view: &LogView, position: Point<Pixels>, cx: &App) -> Target {
    let host = &view.select.host;
    if host.near_text(position, crate::views::row_select::PRESS_SLOP)
        && let Some(hit) = host.hit(position)
        && let super::Row::Line(ix) = view.row_map(cx).at(hit.pos.row)
        && let Some(line) = view.logs.read(cx).state().line(ix)
    {
        let text = crate::views::transcript::visible_text(&line.text);
        let link = super::find_urls(&text)
            .into_iter()
            .find(|link| link.range.contains(&hit.index))
            .map(|link| link.url);
        return Target::Line { text, link };
    }
    Target::Background
}

#[cfg(test)]
#[path = "tests/menu.rs"]
mod tests;
