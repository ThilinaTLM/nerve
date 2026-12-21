//! A [`CodeEditor`] with its floating chrome (docs/ui/floating-toolbars.md):
//! the find/replace and go-to-line panels, and notices at the bottom-start.
//! The editor's actions live in its right-click menu (and keyboard shortcuts);
//! rendered previews keep a top-end toolbar with Save and More. No header or
//! footer rows; the cursor readout belongs to the shell's status bar.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    App, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, Pixels, Point, Render, SharedString, Subscription, Window,
    anchored, deferred, div, point, px,
};

use super::{CodeEditor, CodeEditorEvent, EditAction, SearchOptions, SyntaxFactory};
use crate::components::{
    Button, ButtonStyle, ContextMenu, FloatingLayer, FloatingNotice, FloatingPanel,
    FloatingPanelSize, FloatingToolbar, FloatingToolbarButton, FloatingToolbarGroup,
    FloatingToolbarText, MenuCheck, MenuEntry, TextInput,
};
use crate::icon::IconName;
use crate::text_area::{TextArea, TextAreaEvent};
use crate::theme::Tone;
use crate::{ControlSize, StyledExt};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneEvent {
    /// Save (context menu, preview toolbar or Mod+S); the owner writes the
    /// file and calls [`CodeEditor::mark_saved`].
    SaveRequested,
    /// The user asked to reload the file from disk.
    ReloadRequested,
    /// "Overwrite" on the changed-on-disk notice: save over the new version.
    OverwriteRequested,
    /// "Compare" on the changed-on-disk notice.
    CompareRequested,
    /// The owner's item `n` of the right-click or More menu
    /// ([`CodeEditorPane::set_more_groups`]).
    MoreItem(usize),
    /// Wrap lines was toggled from the right-click or More menu; the owner
    /// can remember it.
    WrapChanged(bool),
    /// The find panel's options changed; the owner can remember them.
    SearchOptionsChanged(SearchOptions),
}

/// An item the owner adds to the editor's menus: an action, or a checked choice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoreItem {
    pub label: SharedString,
    pub check: Option<MenuCheck>,
    pub icon: Option<IconName>,
}

impl MoreItem {
    pub fn action(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            check: None,
            icon: None,
        }
    }

    pub fn checkbox(label: impl Into<SharedString>, checked: bool) -> Self {
        Self {
            label: label.into(),
            check: Some(MenuCheck::Checkbox(checked)),
            icon: None,
        }
    }

    pub fn radio(label: impl Into<SharedString>, checked: bool) -> Self {
        Self {
            label: label.into(),
            check: Some(MenuCheck::Radio(checked)),
            icon: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        if self.check.is_none() {
            self.icon = Some(icon);
        }
        self
    }
}

/// A titled group of owner items in the editor's right-click and More menus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoreGroup {
    pub header: Option<SharedString>,
    pub items: Vec<MoreItem>,
}

impl MoreGroup {
    pub fn new(items: Vec<MoreItem>) -> Self {
        Self {
            header: None,
            items,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }
}

enum Menu {
    More(Point<Pixels>),
    Context(Point<Pixels>),
}

pub struct CodeEditorPane {
    editor: Entity<CodeEditor>,
    find_input: Entity<TextArea>,
    replace_input: Entity<TextArea>,
    goto_input: Entity<TextArea>,
    find_open: bool,
    replace_open: bool,
    goto_open: bool,
    match_case: bool,
    whole_word: bool,
    regex: bool,
    save_error: Option<SharedString>,
    menu: Option<Menu>,
    menu_focus: FocusHandle,
    /// Focus to restore when a keyboard-opened menu closes.
    menu_previous: Option<FocusHandle>,
    /// Focus the first item when the open menu was opened from the keyboard.
    menu_focus_first: bool,
    /// The editor's bounds in the window, for keyboard-opened menus.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    external_change: bool,
    read_only_reason: Option<SharedString>,
    info: Option<SharedString>,
    more_groups: Vec<MoreGroup>,
    /// Whether the editor is on screen (the owner may show a rendered view
    /// instead and keep this pane for its text, notices and preview toolbar).
    source_visible: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PaneEvent> for CodeEditorPane {}

impl Focusable for CodeEditorPane {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.editor.read(cx).focus_handle(cx)
    }
}

fn field(placeholder: &'static str, cx: &mut Context<CodeEditorPane>) -> Entity<TextArea> {
    cx.new(|cx| TextArea::new(cx).single_line(true).placeholder(placeholder))
}

impl CodeEditorPane {
    pub fn new(factory: SyntaxFactory, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| CodeEditor::new(factory, window, cx));
        let find_input = field("Find", cx);
        let replace_input = field("Replace", cx);
        let goto_input = field("Line number", cx);
        let subscriptions = vec![
            cx.subscribe_in(
                &editor,
                window,
                |this, _, event: &CodeEditorEvent, window, cx| match event {
                    CodeEditorEvent::SaveRequested => cx.emit(PaneEvent::SaveRequested),
                    CodeEditorEvent::FindRequested { replace } => {
                        this.open_find(*replace, window, cx)
                    }
                    CodeEditorEvent::GoToLineRequested => this.open_goto(window, cx),
                    CodeEditorEvent::Changed
                    | CodeEditorEvent::CursorMoved { .. }
                    | CodeEditorEvent::FocusChanged(_) => cx.notify(),
                },
            ),
            cx.subscribe(&find_input, |this, _, event: &TextAreaEvent, cx| {
                if matches!(event, TextAreaEvent::Changed) {
                    this.update_search(true, cx);
                }
            }),
        ];
        let mut subscriptions = subscriptions;
        for input in [&find_input, &replace_input, &goto_input] {
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                |this, field, event: &TextAreaEvent, window, cx| match event {
                    TextAreaEvent::Submit => this.field_submit(field, false, window, cx),
                    TextAreaEvent::SubmitBackward => this.field_submit(field, true, window, cx),
                    _ => {}
                },
            ));
        }
        Self {
            editor,
            find_input,
            replace_input,
            goto_input,
            find_open: false,
            replace_open: false,
            goto_open: false,
            match_case: false,
            whole_word: false,
            regex: false,
            save_error: None,
            menu: None,
            menu_focus: cx.focus_handle(),
            menu_previous: None,
            menu_focus_first: false,
            bounds: Rc::new(Cell::new(Bounds::default())),
            external_change: false,
            read_only_reason: None,
            info: None,
            more_groups: Vec::new(),
            source_visible: true,
            _subscriptions: subscriptions,
        }
    }

    pub fn editor(&self) -> &Entity<CodeEditor> {
        &self.editor
    }

    /// Shows or hides the "Changed on disk" notice.
    pub fn set_external_change(&mut self, changed: bool, cx: &mut Context<Self>) {
        if self.external_change != changed {
            self.external_change = changed;
            cx.notify();
        }
    }

    /// Why the last save failed, shown as a warning notice with Retry (and
    /// as a warning dot on a preview toolbar's Save); `None` clears it. The
    /// owner clears it on the next successful save or edit.
    pub fn set_save_error(&mut self, error: Option<String>, cx: &mut Context<Self>) {
        let error = error.map(SharedString::from);
        if self.save_error != error {
            self.save_error = error;
            cx.notify();
        }
    }

    /// Why the file cannot be edited, shown as an info notice.
    pub fn set_read_only_reason(&mut self, reason: Option<SharedString>, cx: &mut Context<Self>) {
        if self.read_only_reason != reason {
            self.read_only_reason = reason;
            cx.notify();
        }
    }

    /// A dismissible info notice ("Restored unsaved changes").
    pub fn set_info_notice(&mut self, info: Option<SharedString>, cx: &mut Context<Self>) {
        if self.info != info {
            self.info = info;
            cx.notify();
        }
    }

    /// `false` while the owner shows a rendered view instead of the editor:
    /// the menu drops its editor-only items. Use [`Self::actions_toolbar`],
    /// [`Self::notices_layer`] and [`Self::more_menu`] to draw the pane's
    /// parts over that view.
    pub fn set_source_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.source_visible != visible {
            self.source_visible = visible;
            cx.notify();
        }
    }

    /// Groups appended to the editor's right-click menu and to a preview's
    /// More menu; a press emits [`PaneEvent::MoreItem`] with the item's flat
    /// index across the groups.
    pub fn set_more_groups(&mut self, groups: Vec<MoreGroup>, cx: &mut Context<Self>) {
        self.more_groups = groups;
        cx.notify();
    }

    /// Applies remembered editor settings without reporting them back.
    pub fn apply_prefs(
        &mut self,
        wrap_lines: bool,
        options: SearchOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.read(cx).soft_wrap() != wrap_lines {
            self.editor
                .update(cx, |e, cx| e.set_soft_wrap(wrap_lines, window, cx));
        }
        self.set_search_options(options, cx);
        cx.notify();
    }

    pub fn wrap_lines(&self, cx: &App) -> bool {
        self.editor.read(cx).soft_wrap()
    }

    pub fn set_wrap_lines(&mut self, wrap: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.read(cx).soft_wrap() == wrap {
            return;
        }
        self.editor
            .update(cx, |e, cx| e.set_soft_wrap(wrap, window, cx));
        cx.emit(PaneEvent::WrapChanged(wrap));
        cx.notify();
    }

    fn toggle_wrap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wrap = !self.editor.read(cx).soft_wrap();
        self.set_wrap_lines(wrap, window, cx);
    }

    fn set_search_options(&mut self, options: SearchOptions, cx: &mut Context<Self>) {
        if self.search_options() == options {
            return;
        }
        self.match_case = options.match_case;
        self.whole_word = options.whole_word;
        self.regex = options.regex;
        self.update_search(false, cx);
        cx.notify();
    }

    fn report_search_options(&self, cx: &mut Context<Self>) {
        cx.emit(PaneEvent::SearchOptionsChanged(self.search_options()));
    }

    fn search_options(&self) -> SearchOptions {
        SearchOptions {
            match_case: self.match_case,
            whole_word: self.whole_word,
            regex: self.regex,
        }
    }

    pub fn open_find(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.goto_open = false;
        self.find_open = true;
        self.replace_open = replace || self.replace_open;
        if let Some(seed) = self.editor.read(cx).selected_single_line(cx) {
            self.find_input.update(cx, |i, cx| i.set_text(seed, cx));
        }
        self.find_input.update(cx, |i, cx| i.select_all_text(cx));
        self.update_search(false, cx);
        cx.notify();
        let focus = self.find_input.read(cx).focus_handle_ref().clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
    }

    pub fn open_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = false;
        self.editor.update(cx, |e, cx| e.close_search(cx));
        self.goto_open = true;
        self.goto_input.update(cx, |i, cx| i.clear(cx));
        cx.notify();
        let focus = self.goto_input.read(cx).focus_handle_ref().clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
    }

    fn close_panels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find_open {
            self.editor.update(cx, |e, cx| e.close_search(cx));
        }
        self.find_open = false;
        self.goto_open = false;
        self.editor.update(cx, |e, cx| e.focus(window, cx));
        cx.notify();
    }

    /// `select_first`: jump to the first match at or after the viewport.
    fn update_search(&mut self, select_first: bool, cx: &mut Context<Self>) {
        let query = self.find_input.read(cx).text().to_string();
        let options = self.search_options();
        self.editor.update(cx, |e, cx| {
            e.set_search(&query, options, cx);
            if select_first && !query.is_empty() {
                e.select_first_match(cx);
            }
        });
        cx.notify();
    }

    fn submit_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.goto_input.read(cx).text().to_string();
        if let Ok(line) = text.trim().parse::<usize>() {
            self.editor
                .update(cx, |e, cx| e.go_to_line(line, window, cx));
            self.goto_open = false;
            cx.notify();
        }
    }

    /// Enter and Shift+Enter in the panels' fields.
    fn field_submit(
        &mut self,
        field: &Entity<TextArea>,
        backward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if *field == self.goto_input {
            if !backward {
                self.submit_goto(window, cx);
            }
        } else if *field == self.replace_input {
            if !backward {
                let with = self.replace_input.read(cx).text().to_string();
                self.editor
                    .update(cx, |e, cx| e.replace_current(&with, window, cx));
            }
        } else {
            self.editor.update(cx, |e, cx| e.step_search(!backward, cx));
        }
    }

    /// Save and More: the toolbar the pane keeps under a rendered preview.
    pub fn actions_toolbar(&mut self, cx: &mut Context<Self>) -> FloatingToolbar {
        let dirty = self.editor.read(cx).is_dirty();
        let save_error = self.save_error.clone();
        let read_only = self.editor.read(cx).is_read_only();
        let this = cx.entity();
        let (save, more) = (this.clone(), this);
        let actions = FloatingToolbarGroup::new()
            .child(
                FloatingToolbarButton::new("code-save", "Save")
                    .icon(IconName::Save)
                    .shortcut(shortcut_hint("S"))
                    .disabled(!dirty || read_only)
                    .when_some(save_error, |b, error| {
                        b.indicator(Tone::Warning, format!("failed: {error}"))
                    })
                    .when(dirty && self.save_error.is_none(), |b| {
                        b.indicator(Tone::Brand, "unsaved changes")
                    })
                    .on_click(move |_, _, cx| {
                        save.update(cx, |_, cx| cx.emit(PaneEvent::SaveRequested))
                    }),
            )
            .child(
                FloatingToolbarButton::new("code-more", "More")
                    .icon(IconName::Ellipsis)
                    .on_click(move |event, window, cx| {
                        let at = event.position();
                        more.update(cx, |p, cx| p.open_menu(Menu::More(at), false, window, cx))
                    }),
            );
        FloatingToolbar::new("code-toolbar", "Editor actions").group(actions)
    }

    fn find_panel(&self, cx: &mut Context<Self>) -> FloatingPanel {
        let (current, total) = self.editor.read(cx).search_counts(cx);
        let has_query = !self.find_input.read(cx).is_empty();
        let error = self.editor.read(cx).search_error().map(str::to_string);
        let readout = if !has_query {
            String::new()
        } else if error.is_some() {
            "Invalid".to_string()
        } else if total == 0 {
            "No results".to_string()
        } else {
            format!("{current}/{total}")
        };
        let this = cx.entity();
        let (case, word, regex, prev, next, close, all, one, toggle) = (
            this.clone(),
            this.clone(),
            this.clone(),
            this.clone(),
            this.clone(),
            this.clone(),
            this.clone(),
            this.clone(),
            this,
        );
        let mut panel = FloatingPanel::new("code-find-panel", "Find and replace")
            .size(FloatingPanelSize::Large)
            .child(
                div()
                    .h_flex()
                    .gap_0p5()
                    .child(
                        FloatingToolbarButton::new("code-replace-toggle", "Toggle replace")
                            .icon(if self.replace_open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .on_click(move |_, _, cx| {
                                toggle.update(cx, |p, cx| {
                                    p.replace_open = !p.replace_open;
                                    cx.notify()
                                })
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(TextInput::new(&self.find_input).error(error.clone())),
                    )
                    .child({
                        let text = FloatingToolbarText::new(readout);
                        if error.is_some() {
                            text.destructive()
                        } else {
                            text
                        }
                    })
                    .child(
                        FloatingToolbarButton::new("code-case", "Match case")
                            .text("Aa")
                            .pressed(self.match_case)
                            .on_click(move |_, _, cx| {
                                case.update(cx, |p, cx| {
                                    p.match_case = !p.match_case;
                                    p.update_search(false, cx);
                                    p.report_search_options(cx);
                                })
                            }),
                    )
                    .child(
                        FloatingToolbarButton::new("code-word", "Whole word")
                            .text("W")
                            .pressed(self.whole_word)
                            .on_click(move |_, _, cx| {
                                word.update(cx, |p, cx| {
                                    p.whole_word = !p.whole_word;
                                    p.update_search(false, cx);
                                    p.report_search_options(cx);
                                })
                            }),
                    )
                    .child(
                        FloatingToolbarButton::new("code-regex", "Regular expression")
                            .text(".*")
                            .pressed(self.regex)
                            .on_click(move |_, _, cx| {
                                regex.update(cx, |p, cx| {
                                    p.regex = !p.regex;
                                    p.update_search(false, cx);
                                    p.report_search_options(cx);
                                })
                            }),
                    )
                    .child(
                        FloatingToolbarButton::new("code-prev", "Previous match")
                            .icon(IconName::ArrowUp)
                            .shortcut("Shift+Enter")
                            .on_click(move |_, _, cx| {
                                prev.update(cx, |p, cx| {
                                    p.editor.update(cx, |e, cx| e.step_search(false, cx))
                                })
                            }),
                    )
                    .child(
                        FloatingToolbarButton::new("code-next", "Next match")
                            .icon(IconName::ArrowDown)
                            .shortcut("Enter")
                            .on_click(move |_, _, cx| {
                                next.update(cx, |p, cx| {
                                    p.editor.update(cx, |e, cx| e.step_search(true, cx))
                                })
                            }),
                    )
                    .child(
                        FloatingToolbarButton::new("code-find-close", "Close")
                            .icon(IconName::X)
                            .shortcut("Esc")
                            .on_click(move |_, window, cx| {
                                close.update(cx, |p, cx| p.close_panels(window, cx))
                            }),
                    ),
            );
        if self.replace_open {
            panel = panel.child(
                div()
                    .h_flex()
                    .gap_0p5()
                    .pl(px(26.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(TextInput::new(&self.replace_input)),
                    )
                    .child(
                        FloatingToolbarButton::new("code-replace-one", "Replace")
                            .text("Replace")
                            .disabled(total == 0)
                            .on_click(move |_, window, cx| {
                                one.update(cx, |p, cx| {
                                    let with = p.replace_input.read(cx).text().to_string();
                                    p.editor
                                        .update(cx, |e, cx| e.replace_current(&with, window, cx))
                                })
                            }),
                    )
                    .child(
                        FloatingToolbarButton::new("code-replace-all", "Replace all")
                            .text("All")
                            .disabled(total == 0)
                            .on_click(move |_, window, cx| {
                                all.update(cx, |p, cx| {
                                    let with = p.replace_input.read(cx).text().to_string();
                                    p.editor
                                        .update(cx, |e, cx| e.replace_all(&with, window, cx))
                                })
                            }),
                    ),
            );
        }
        panel
    }

    fn goto_panel(&self, cx: &mut Context<Self>) -> FloatingPanel {
        let lines = self.editor.read(cx).cursor_info(cx).lines;
        let this = cx.entity();
        FloatingPanel::new("code-goto-panel", "Go to line")
            .size(FloatingPanelSize::Small)
            .child(
                div()
                    .h_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(TextInput::new(&self.goto_input)),
                    )
                    .child(FloatingToolbarText::new(format!("of {lines}")))
                    .child(
                        FloatingToolbarButton::new("code-goto-close", "Close")
                            .icon(IconName::X)
                            .on_click(move |_, window, cx| {
                                this.update(cx, |p, cx| p.close_panels(window, cx))
                            }),
                    ),
            )
    }

    fn menu_entries(&self, cx: &mut Context<Self>) -> Option<(Point<Pixels>, Vec<MenuEntry>)> {
        let menu = self.menu.as_ref()?;
        let this = cx.entity();
        let run = |label: &'static str, f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let this = this.clone();
            MenuEntry::item(label, move |window, cx| {
                this.update(cx, |p, cx| f(p, window, cx))
            })
        };
        let edit = |label: &'static str, action: EditAction| {
            let this = this.clone();
            MenuEntry::item(label, move |window, cx| {
                let editor = this.read(cx).editor.clone();
                editor.update(cx, |e, cx| e.dispatch_edit(action, window, cx))
            })
        };
        let (at, entries) = match menu {
            Menu::More(at) => {
                let mut entries = Vec::new();
                if self.source_visible {
                    entries.push(
                        run("Go to line", |p, window, cx| p.open_goto(window, cx))
                            .icon(IconName::Hash)
                            .shortcut(shortcut_hint("G")),
                    );
                    let wrap = self.editor.read(cx).soft_wrap();
                    let this = this.clone();
                    entries.push(
                        MenuEntry::item("Wrap lines", move |window, cx| {
                            this.update(cx, |p, cx| p.toggle_wrap(window, cx))
                        })
                        .checked(wrap),
                    );
                }
                entries.push(
                    run("Reload from disk", |_, _, cx| {
                        cx.emit(PaneEvent::ReloadRequested)
                    })
                    .icon(IconName::RotateCcw),
                );
                push_more_groups(&mut entries, &self.more_groups, &this, false);
                (*at, entries)
            }
            Menu::Context(at) => {
                let mut entries = Vec::new();
                if self.source_visible {
                    let (dirty, read_only, wrap, selected) = {
                        let editor = self.editor.read(cx);
                        (
                            editor.is_dirty(),
                            editor.is_read_only(),
                            editor.soft_wrap(),
                            editor.cursor_info(cx).selected > 0,
                        )
                    };
                    entries.push(
                        edit("Cut", EditAction::Cut)
                            .icon(IconName::Scissors)
                            .shortcut(shortcut_hint("X"))
                            .disabled(!selected || read_only),
                    );
                    entries.push(
                        edit("Copy", EditAction::Copy)
                            .icon(IconName::Copy)
                            .shortcut(shortcut_hint("C"))
                            .disabled(!selected),
                    );
                    entries.push(
                        edit("Paste", EditAction::Paste)
                            .icon(IconName::ClipboardPaste)
                            .shortcut(shortcut_hint("V"))
                            .disabled(read_only),
                    );
                    entries.push(
                        edit("Select all", EditAction::SelectAll)
                            .icon(IconName::TextSelect)
                            .shortcut(shortcut_hint("A")),
                    );
                    entries.push(MenuEntry::Separator);
                    entries.push(
                        run("Find", |p, window, cx| p.open_find(false, window, cx))
                            .icon(IconName::Search)
                            .shortcut(shortcut_hint("F")),
                    );
                    entries.push(
                        run("Go to line", |p, window, cx| p.open_goto(window, cx))
                            .icon(IconName::Hash)
                            .shortcut(shortcut_hint("G")),
                    );
                    entries.push(MenuEntry::Separator);
                    entries.push(
                        run("Save", |_, _, cx| cx.emit(PaneEvent::SaveRequested))
                            .icon(IconName::Save)
                            .shortcut(shortcut_hint("S"))
                            .disabled(!dirty || read_only),
                    );
                    entries.push(
                        run("Reload from disk", |_, _, cx| {
                            cx.emit(PaneEvent::ReloadRequested)
                        })
                        .icon(IconName::RotateCcw),
                    );
                    entries.push(MenuEntry::Separator);
                    entries.push(
                        run("Wrap lines", |p, window, cx| p.toggle_wrap(window, cx)).checked(wrap),
                    );
                }
                push_more_groups(&mut entries, &self.more_groups, &this, self.source_visible);
                (*at, entries)
            }
        };
        Some((at, entries))
    }
}

/// Shortcut hint for a secondary-modifier key (`S` → `⌘S` / `Ctrl+S`).
fn shortcut_hint(key: &str) -> SharedString {
    if cfg!(target_os = "macos") {
        format!("⌘{key}").into()
    } else {
        format!("Ctrl+{key}").into()
    }
}

/// Appends owner groups to a menu, numbering the items across groups.
/// `merge_first` continues the current section with a leading headerless
/// group instead of separating it (the editor's View section).
fn push_more_groups(
    entries: &mut Vec<MenuEntry>,
    groups: &[MoreGroup],
    this: &Entity<CodeEditorPane>,
    merge_first: bool,
) {
    let mut index = 0;
    let mut owner_started = false;
    for group in groups {
        if group.items.is_empty() {
            continue;
        }
        let header = group.header.is_some();
        let merge = merge_first && !owner_started && !header;
        if !entries.is_empty() && !merge && (!owner_started || !header) {
            entries.push(MenuEntry::Separator);
        }
        if let Some(header) = &group.header {
            entries.push(MenuEntry::Header(header.clone()));
        }
        for item in &group.items {
            let ix = index;
            index += 1;
            let this = this.clone();
            let entry = MenuEntry::item(item.label.clone(), move |_, cx| {
                this.update(cx, |_, cx| cx.emit(PaneEvent::MoreItem(ix)))
            });
            let entry = match item.icon {
                Some(icon) => entry.icon(icon),
                None => entry,
            };
            entries.push(match item.check {
                Some(MenuCheck::Checkbox(checked)) => entry.checked(checked),
                Some(MenuCheck::Radio(selected)) => entry.radio(selected),
                None => entry,
            });
        }
        owner_started = true;
    }
}

fn is_menu_key(keystroke: &gpui::Keystroke) -> bool {
    let m = &keystroke.modifiers;
    let plain = !m.control && !m.alt && !m.platform;
    plain && ((keystroke.key == "f10" && m.shift) || keystroke.key == "menu")
}

impl CodeEditorPane {
    fn open_menu(
        &mut self,
        menu: Menu,
        focus_menu: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = Some(menu);
        self.menu_focus_first = focus_menu;
        if focus_menu {
            if !self.menu_focus.contains_focused(window, cx) {
                self.menu_previous = window.focused(cx);
            }
            window.focus(&self.menu_focus, cx);
        }
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            self.menu_focus_first = false;
            if let Some(previous) = self.menu_previous.take() {
                if self.menu_focus.contains_focused(window, cx) || window.focused(cx).is_none() {
                    window.focus(&previous, cx);
                }
            } else if self.menu_focus.contains_focused(window, cx) {
                self.editor.update(cx, |e, cx| e.focus(window, cx));
            }
            cx.notify();
        }
    }

    /// The More or context menu, when one is open.
    pub fn more_menu(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let (at, entries) = self.menu_entries(cx)?;
        let this = cx.entity();
        let out = cx.entity();
        let escape = out.clone();
        let mut menu = ContextMenu::new("code-menu", entries).aria_label("Editor actions");
        if self.menu_focus_first {
            menu = menu.focus_first();
        }
        Some(
            deferred(
                anchored().position(at).snap_to_window().child(
                    div()
                        .track_focus(&self.menu_focus)
                        .on_mouse_down_out(move |_, window, cx| {
                            out.update(cx, |p, cx| p.close_menu(window, cx))
                        })
                        .on_key_down(move |event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "escape" {
                                escape.update(cx, |p, cx| p.close_menu(window, cx));
                                cx.stop_propagation();
                            }
                        })
                        .child(menu.on_dismiss(move |window, cx| {
                            this.update(cx, |p, cx| p.close_menu(window, cx))
                        })),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    fn add_notices(&self, mut layer: FloatingLayer, cx: &mut Context<Self>) -> FloatingLayer {
        if let Some(reason) = self.read_only_reason.clone() {
            layer = layer.bottom_start(FloatingNotice::new("code-read-only", reason));
        }
        if let Some(info) = self.info.clone() {
            let dismiss = cx.entity();
            layer = layer.bottom_start(FloatingNotice::new("code-info", info).on_dismiss(
                move |_, _, cx| dismiss.update(cx, |p, cx| p.set_info_notice(None, cx)),
            ));
        }
        if let Some(error) = self.save_error.clone() {
            let retry = cx.entity();
            layer = layer.bottom_start(
                FloatingNotice::new("code-save-error", format!("Couldn't save: {error}"))
                    .warning()
                    .action(
                        Button::new("code-save-retry", "Retry")
                            .style(ButtonStyle::Ghost)
                            .size(ControlSize::Small)
                            .on_click(move |_, _, cx| {
                                retry.update(cx, |_, cx| cx.emit(PaneEvent::SaveRequested))
                            }),
                    ),
            );
        }
        if self.external_change {
            let action = |id: &'static str, label: &'static str, event: PaneEvent| {
                let this = cx.entity();
                Button::new(id, label)
                    .style(ButtonStyle::Ghost)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| this.update(cx, |_, cx| cx.emit(event)))
            };
            layer = layer.bottom_start(
                FloatingNotice::new("code-external", "Changed on disk")
                    .warning()
                    .action(
                        div()
                            .h_flex()
                            .child(action("code-reload", "Reload", PaneEvent::ReloadRequested))
                            .child(action(
                                "code-overwrite",
                                "Overwrite",
                                PaneEvent::OverwriteRequested,
                            ))
                            .child(action(
                                "code-compare",
                                "Compare",
                                PaneEvent::CompareRequested,
                            )),
                    ),
            );
        }
        layer
    }

    /// The pane's notices (read-only, save error, changed on disk, info)
    /// alone, for an owner that shows a rendered view over this pane.
    pub fn notices_layer(&mut self, cx: &mut Context<Self>) -> FloatingLayer {
        self.add_notices(FloatingLayer::new(), cx)
    }
}

impl Render for CodeEditorPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
        let mut layer = FloatingLayer::new();
        if self.find_open {
            layer = layer.top_end_below(self.find_panel(cx));
        }
        if self.goto_open {
            layer = layer.top_end_below(self.goto_panel(cx));
        }
        layer = self.add_notices(layer, cx);
        let menu = self.more_menu(window, cx);
        let in_panel = self.find_open || self.goto_open;
        let bounds = self.bounds.clone();
        div()
            .relative()
            .size_full()
            .on_children_prepainted(move |children, _, _| {
                if let Some(first) = children.first() {
                    bounds.set(*first);
                }
            })
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if is_menu_key(&event.keystroke) {
                    let at = this.bounds.get().origin + point(px(24.), px(24.));
                    this.open_menu(Menu::Context(at), true, window, cx);
                    cx.stop_propagation();
                }
            }))
            .when(in_panel, |el| {
                el.on_action(
                    cx.listener(|this, _: &crate::text_area::Escape, window, cx| {
                        this.close_panels(window, cx)
                    }),
                )
            })
            .child(
                div()
                    .size_full()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            this.open_menu(Menu::Context(event.position), false, window, cx);
                        }),
                    )
                    .child(self.editor.clone()),
            )
            .child(layer)
            .children(menu)
    }
}
