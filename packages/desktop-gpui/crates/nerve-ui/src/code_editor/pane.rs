//! A [`CodeEditor`] with its floating chrome (docs/ui/floating-toolbars.md):
//! a top-end toolbar (find, save, wrap, more), the find/replace and go-to-line
//! panels under it, and notices at the bottom-start. No header or footer rows;
//! the cursor readout belongs to the shell's status bar.

use gpui::prelude::*;
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, MouseButton,
    MouseDownEvent, Pixels, Point, Render, SharedString, Subscription, Window, anchored, deferred,
    div, px,
};

use super::{CodeEditor, CodeEditorEvent, EditAction, SearchOptions, SyntaxFactory};
use crate::components::{
    Button, ButtonStyle, ContextMenu, FloatingLayer, FloatingNotice, FloatingPanel,
    FloatingPanelSize, FloatingToolbar, FloatingToolbarButton, FloatingToolbarGroup,
    FloatingToolbarText, MenuEntry, TextInput,
};
use crate::icon::IconName;
use crate::text_area::{TextArea, TextAreaEvent};
use crate::theme::Tone;
use crate::{ControlSize, StyledExt};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneEvent {
    /// Save (button or Mod+S); the owner writes the file and calls
    /// [`CodeEditor::mark_saved`].
    SaveRequested,
    /// The user asked to reload the file from disk.
    ReloadRequested,
    /// "Overwrite" on the changed-on-disk notice: save over the new version.
    OverwriteRequested,
    /// "Compare" on the changed-on-disk notice.
    CompareRequested,
    /// The owner's item `n` of the More menu ([`CodeEditorPane::set_more_items`]).
    MoreItem(usize),
}

/// An item the owner adds to the More menu (auto save modes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoreItem {
    pub label: SharedString,
    /// Drawn with a check, for the current choice of a group.
    pub selected: bool,
}

/// Builds the entries the owner adds to the editor's right-click menu.
pub type ContextMenuItems = std::rc::Rc<dyn Fn(&mut Window, &mut gpui::App) -> Vec<MenuEntry>>;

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
    external_change: bool,
    read_only_reason: Option<SharedString>,
    info: Option<SharedString>,
    more_items: Vec<MoreItem>,
    context_items: Option<ContextMenuItems>,
    /// Whether the editor is on screen (the owner may show a rendered view
    /// instead and keep this pane for its text, toolbar and menu).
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
            external_change: false,
            read_only_reason: None,
            info: None,
            more_items: Vec::new(),
            context_items: None,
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

    /// Why the last save failed, shown as a warning dot on Save with the
    /// reason in its tooltip; `None` clears it. The owner clears it on the
    /// next successful save or edit.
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

    /// Items appended to the More menu; a press emits [`PaneEvent::MoreItem`].
    pub fn set_more_items(&mut self, items: Vec<MoreItem>, cx: &mut Context<Self>) {
        self.more_items = items;
        cx.notify();
    }

    /// Entries the owner appends (after a separator) to the right-click menu.
    pub fn set_context_items(&mut self, items: Option<ContextMenuItems>, cx: &mut Context<Self>) {
        self.context_items = items;
        cx.notify();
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

    /// Save and More only: the actions the pane keeps under a rendered view.
    pub fn actions_toolbar(&mut self, cx: &mut Context<Self>) -> FloatingToolbar {
        self.toolbar(false, cx)
    }

    fn toolbar(&self, full: bool, cx: &mut Context<Self>) -> FloatingToolbar {
        let dirty = self.editor.read(cx).is_dirty();
        let save_error = self.save_error.clone();
        let wrap = self.editor.read(cx).soft_wrap();
        let read_only = self.editor.read(cx).is_read_only();
        let this = cx.entity();
        let (find, save, more) = (this.clone(), this.clone(), this.clone());
        let wrap_this = this;
        let mut actions = FloatingToolbarGroup::new().child(
            FloatingToolbarButton::new("code-save", "Save")
                .icon(IconName::Save)
                .shortcut(if cfg!(target_os = "macos") {
                    "⌘S"
                } else {
                    "Ctrl+S"
                })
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
        );
        if full {
            actions = actions.child(
                FloatingToolbarButton::new("code-wrap", "Wrap lines")
                    .text("Wrap")
                    .pressed(wrap)
                    .on_click(move |_, window, cx| {
                        wrap_this.update(cx, |p, cx| {
                            p.editor.update(cx, |e, cx| {
                                let wrap = !e.soft_wrap();
                                e.set_soft_wrap(wrap, window, cx)
                            })
                        })
                    }),
            );
        }
        actions = actions.child(
            FloatingToolbarButton::new("code-more", "More")
                .icon(IconName::Ellipsis)
                .on_click(move |event, _, cx| {
                    let at = event.position();
                    more.update(cx, |p, cx| {
                        p.menu = Some(Menu::More(at));
                        cx.notify();
                    })
                }),
        );
        let mut bar = FloatingToolbar::new("code-toolbar", "Editor actions");
        if full {
            bar = bar.group(
                FloatingToolbarGroup::new().child(
                    FloatingToolbarButton::new("code-find", "Find")
                        .icon(IconName::Search)
                        .shortcut(if cfg!(target_os = "macos") {
                            "⌘F"
                        } else {
                            "Ctrl+F"
                        })
                        .pressed(self.find_open)
                        .on_click(move |_, window, cx| {
                            find.update(cx, |p, cx| p.open_find(false, window, cx))
                        }),
                ),
            );
        }
        bar.group(actions)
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
                                    p.update_search(false, cx)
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
                                    p.update_search(false, cx)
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
                                    p.update_search(false, cx)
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

    fn menu_entries(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Point<Pixels>, Vec<MenuEntry>)> {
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
                            .shortcut(go_to_hint()),
                    );
                }
                entries.extend([run("Reload from disk", |_, _, cx| {
                    cx.emit(PaneEvent::ReloadRequested)
                })]);
                if !self.more_items.is_empty() {
                    entries.push(MenuEntry::Separator);
                }
                for (ix, item) in self.more_items.iter().enumerate() {
                    let this = this.clone();
                    let entry = MenuEntry::item(item.label.clone(), move |_, cx| {
                        this.update(cx, |_, cx| cx.emit(PaneEvent::MoreItem(ix)))
                    });
                    entries.push(if item.selected {
                        entry.icon(IconName::Check)
                    } else {
                        entry
                    });
                }
                (*at, entries)
            }
            Menu::Context(at) => {
                let mut entries = vec![
                    edit("Cut", EditAction::Cut),
                    edit("Copy", EditAction::Copy),
                    edit("Paste", EditAction::Paste),
                    edit("Select all", EditAction::SelectAll),
                    run("Find", |p, window, cx| p.open_find(false, window, cx)),
                ];
                if let Some(items) = &self.context_items {
                    let extra = items(window, cx);
                    if !extra.is_empty() {
                        entries.push(MenuEntry::Separator);
                        entries.extend(extra);
                    }
                }
                (*at, entries)
            }
        };
        Some((at, entries))
    }
}

fn go_to_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘G"
    } else {
        "Ctrl+G"
    }
}

impl CodeEditorPane {
    /// The More or context menu, when one is open.
    pub fn more_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let (at, entries) = self.menu_entries(window, cx)?;
        let this = cx.entity();
        let out = cx.entity();
        Some(
            deferred(
                anchored().position(at).snap_to_window().child(
                    div()
                        .track_focus(&self.menu_focus)
                        .on_mouse_down_out(move |_, _, cx| {
                            out.update(cx, |p, cx| {
                                p.menu = None;
                                cx.notify()
                            })
                        })
                        .child(
                            ContextMenu::new("code-menu", entries).on_dismiss(move |_, cx| {
                                this.update(cx, |p, cx| {
                                    p.menu = None;
                                    cx.notify()
                                })
                            }),
                        ),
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

    /// The pane's notices (read-only, changed on disk, info) alone, for an
    /// owner that shows a rendered view over this pane.
    pub fn notices_layer(&mut self, cx: &mut Context<Self>) -> FloatingLayer {
        self.add_notices(FloatingLayer::new(), cx)
    }
}

impl Render for CodeEditorPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut layer = FloatingLayer::new().top_end(self.toolbar(true, cx));
        if self.find_open {
            layer = layer.top_end_below(self.find_panel(cx));
        }
        if self.goto_open {
            layer = layer.top_end_below(self.goto_panel(cx));
        }
        layer = self.add_notices(layer, cx);
        let menu = self.more_menu(window, cx);
        let in_panel = self.find_open || self.goto_open;
        div()
            .relative()
            .size_full()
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
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.menu = Some(Menu::Context(event.position));
                            cx.notify();
                        }),
                    )
                    .child(self.editor.clone()),
            )
            .child(layer)
            .children(menu)
    }
}
