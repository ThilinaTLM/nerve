//! A code editor: [`CodeEditor`] wraps the `gpui-base` editing engine so the
//! rest of the app never imports it. Colors and font come from the theme,
//! highlighting from a [`CodeSyntax`] the app supplies, and the chrome
//! (find, go to line, save) lives in [`CodeEditorPane`] as floating items.
//!
//! The engine handles typing, undo/redo, multi-cursor (Alt+click, Ctrl+Alt+
//! Up/Down), auto-indent, bracket closing, tab/shift-tab, soft wrap, folding
//! and plain-text search. This module adds Mod+D / Mod+Shift+L, dirty tracking
//! against a saved baseline, cursor readouts and the shortcuts below.

mod pane;
mod syntax;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, KeyBinding, Render,
    SharedString, Subscription, Window, actions, div, rems,
};
use gpui_base::input::{
    DiagnosticColors, Editor, EditorState, InputEditorStyle, InputEvent, Position, RopeExt as _,
    TabSize,
};

pub use gpui_base::input::Rope;
pub use pane::{CodeEditorPane, MoreItem, PaneEvent, SaveStatus};
pub use syntax::{CodeSyntax, SyntaxFactory, TextEdit};

use crate::icon::{Icon, IconName};
use crate::label::TextColor;
use crate::style::{IconSize, TextRole};
use crate::theme::{ActiveTheme, ThemeId};

actions!(
    code_editor,
    [
        Save,
        Find,
        Replace,
        GoToLine,
        SelectNextOccurrence,
        SelectAllOccurrences,
        Fold,
        Unfold,
        FoldAll,
        UnfoldAll,
    ]
);

/// The engine's key context for its editing surface.
const ENGINE_CONTEXT: &str = "Input";

/// Registers the engine's key bindings and ours. Call once at startup, after
/// the theme is set.
pub fn bind_keys(cx: &mut App) {
    gpui_base::init(cx);
    // Later bindings in the same context win, so these override the engine's
    // (`ctrl-f` is "move right" there, `ctrl-h` is both backspace and replace).
    let ctx = Some(ENGINE_CONTEXT);
    cx.bind_keys([
        KeyBinding::new(crate::secondary!("s"), Save, ctx),
        KeyBinding::new(crate::secondary!("f"), Find, ctx),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-alt-f"
            } else {
                "ctrl-h"
            },
            Replace,
            ctx,
        ),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-g"
            } else {
                "ctrl-g"
            },
            GoToLine,
            ctx,
        ),
        KeyBinding::new(crate::secondary!("d"), SelectNextOccurrence, ctx),
        KeyBinding::new(crate::secondary!("shift-l"), SelectAllOccurrences, ctx),
        KeyBinding::new(crate::secondary!("shift-["), Fold, ctx),
        KeyBinding::new(crate::secondary!("shift-]"), Unfold, ctx),
        // Layouts that report the shifted character as the key.
        KeyBinding::new(crate::secondary!("{"), Fold, ctx),
        KeyBinding::new(crate::secondary!("}"), Unfold, ctx),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-alt-["
            } else {
                "ctrl-alt-["
            },
            FoldAll,
            ctx,
        ),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-alt-]"
            } else {
                "ctrl-alt-]"
            },
            UnfoldAll,
            ctx,
        ),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeEditorEvent {
    /// The text changed (the dirty state may have too).
    Changed,
    /// The cursor, selection or cursor count changed.
    CursorMoved,
    /// Mod+S.
    SaveRequested,
    /// Mod+F (`replace: false`) or the replace shortcut.
    FindRequested { replace: bool },
    /// The go-to-line shortcut.
    GoToLineRequested,
}

/// Where the cursor is, for a status bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorInfo {
    /// 1-based line and column (columns count characters).
    pub line: usize,
    pub column: usize,
    /// Selected characters over all cursors.
    pub selected: usize,
    pub cursors: usize,
    pub lines: usize,
}

/// How a file indents, detected on open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Indent {
    pub hard_tabs: bool,
    pub size: usize,
}

pub struct CodeEditor {
    state: Entity<EditorState>,
    factory: SyntaxFactory,
    /// The text as last saved; the editor is dirty when it differs.
    baseline: Rope,
    dirty: bool,
    language: SharedString,
    read_only: bool,
    soft_wrap: bool,
    indent: Indent,
    crlf: bool,
    applied_theme: Option<ThemeId>,
    last_cursor: Option<CursorInfo>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<CodeEditorEvent> for CodeEditor {}

impl Focusable for CodeEditor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.read(cx).focus_handle(cx)
    }
}

impl CodeEditor {
    pub fn new(factory: SyntaxFactory, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .folding(true)
                .line_number(true)
                .indent_guides(true)
                .auto_close(true)
                .smart_indent(true)
                .soft_wrap(false)
                .tab_size(TabSize {
                    tab_size: 4,
                    hard_tabs: false,
                })
        });
        let subscriptions = vec![
            cx.subscribe(&state, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.refresh_dirty(cx);
                    cx.emit(CodeEditorEvent::Changed);
                }
            }),
            // The engine notifies on every cursor move; report the ones that
            // change what a status bar shows.
            cx.observe(&state, |this, _, cx| {
                let info = this.cursor_info(cx);
                if this.last_cursor.as_ref() != Some(&info) {
                    this.last_cursor = Some(info);
                    cx.emit(CodeEditorEvent::CursorMoved);
                }
            }),
        ];
        Self {
            state,
            factory,
            baseline: Rope::default(),
            dirty: false,
            language: "text".into(),
            read_only: false,
            soft_wrap: false,
            indent: Indent {
                hard_tabs: false,
                size: 4,
            },
            crlf: false,
            applied_theme: None,
            last_cursor: None,
            _subscriptions: subscriptions,
        }
    }

    /// Replaces the document. `language` is a name the syntax factory knows;
    /// `None` shows plain text. The text becomes the saved baseline.
    pub fn open(
        &mut self,
        text: &str,
        language: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.indent = detect_indent(text);
        self.crlf = text.contains("\r\n");
        let language: SharedString = language.unwrap_or("text").to_string().into();
        let factory = self.factory.clone();
        let indent = self.indent;
        self.state.update(cx, |state, cx| {
            state.set_tab_size(
                TabSize {
                    tab_size: indent.size,
                    hard_tabs: indent.hard_tabs,
                },
                cx,
            );
            let adapter: gpui_base::input::InputHighlighterFactory = Rc::new(move |name| {
                let inner = factory(name)?;
                Some(Box::new(syntax::Adapter {
                    language: name.to_string().into(),
                    inner,
                }))
            });
            state.set_highlighter_factory(adapter, cx);
            state.set_highlighter(language.clone(), cx);
            state.set_value(text.to_string(), window, cx);
            // Folds come from the tree the highlighter just built.
            state.set_folding(true, window, cx);
        });
        self.language = language;
        self.baseline = self.state.read(cx).text().clone();
        self.dirty = false;
        self.applied_theme = None;
        self.last_cursor = None;
        cx.emit(CodeEditorEvent::Changed);
        cx.notify();
    }

    /// Replaces the text without moving the saved baseline: the editor is
    /// dirty when `text` differs from what was opened (a restored draft).
    pub fn set_unsaved_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            state.set_value(text.to_string(), window, cx)
        });
        self.refresh_dirty(cx);
        cx.emit(CodeEditorEvent::Changed);
        cx.notify();
    }

    pub fn text(&self, cx: &App) -> String {
        self.state.read(cx).text().to_string()
    }

    pub fn rope(&self, cx: &App) -> Rope {
        self.state.read(cx).text().clone()
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// The current text is what is on disk now.
    pub fn mark_saved(&mut self, cx: &mut Context<Self>) {
        let current = self.state.read(cx).text().clone();
        self.mark_saved_as(current, cx);
    }

    /// `saved` (a snapshot of the text, from [`Self::rope`]) is what is on
    /// disk now; edits made since stay unsaved.
    pub fn mark_saved_as(&mut self, saved: Rope, cx: &mut Context<Self>) {
        self.baseline = saved;
        self.refresh_dirty(cx);
        cx.emit(CodeEditorEvent::Changed);
    }

    fn refresh_dirty(&mut self, cx: &mut Context<Self>) {
        let dirty = is_dirty(self.state.read(cx).text(), &self.baseline);
        if dirty != self.dirty {
            self.dirty = dirty;
            cx.notify();
        }
    }

    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        self.read_only = read_only;
        self.state.update(cx, |s, cx| s.set_readonly(read_only, cx));
        cx.notify();
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn soft_wrap(&self) -> bool {
        self.soft_wrap
    }

    pub fn set_soft_wrap(&mut self, wrap: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.soft_wrap = wrap;
        self.state
            .update(cx, |s, cx| s.set_soft_wrap(wrap, window, cx));
        cx.notify();
    }

    pub fn indent(&self) -> Indent {
        self.indent
    }

    pub fn uses_crlf(&self) -> bool {
        self.crlf
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |s, cx| s.focus(window, cx));
    }

    pub fn cursor_info(&self, cx: &App) -> CursorInfo {
        let state = self.state.read(cx);
        let text = state.text();
        let selections = state.selections();
        let cursor = state.cursor();
        let row = text.offset_to_point(cursor).row;
        let start = text.line_start_offset(row);
        let column = text.slice(start..cursor.max(start)).chars().count() + 1;
        CursorInfo {
            line: row + 1,
            column,
            selected: selections
                .iter()
                .map(|(r, _)| text.slice(r.clone()).chars().count())
                .sum(),
            cursors: selections.len(),
            lines: text.lines_len(),
        }
    }

    /// Moves the cursor to the 1-based `line`, unfolding what hides it.
    pub fn go_to_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let last = state.text().lines_len();
            let line = line.clamp(1, last.max(1)) - 1;
            state.unfold_at(Position::new(line as u32, 0), cx);
            state.set_cursor_position(Position::new(line as u32, 0), window, cx);
        });
    }

    pub fn fold_all(&mut self, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| s.fold_all(cx));
    }

    pub fn unfold_all(&mut self, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| s.unfold_all(cx));
    }

    /// Folds (or unfolds) the innermost fold starting on or containing the
    /// cursor line.
    pub fn fold_at_cursor(&mut self, fold: bool, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let row = state.text().offset_to_point(state.cursor()).row;
            let target = state
                .fold_candidates()
                .iter()
                .filter(|f| f.start_line <= row && row <= f.end_line)
                .max_by_key(|f| f.start_line)
                .map(|f| f.start_line);
            if let Some(line) = target {
                state.set_folded(line, fold, cx);
            }
        });
    }

    // ----- search -----

    /// Highlights matches of `query` (plain text) and reports how many.
    pub fn set_search(
        &mut self,
        query: &str,
        match_case: bool,
        whole_word: bool,
        cx: &mut Context<Self>,
    ) {
        self.state.update(cx, |state, cx| {
            state.set_search_whole_word(whole_word, cx);
            state.set_search_query(query, !match_case, cx);
        });
    }

    pub fn close_search(&mut self, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| s.close_search(cx));
    }

    /// `(current 1-based, total)`; current is 0 without a match.
    pub fn search_counts(&self, cx: &App) -> (usize, usize) {
        let matcher = &self.state.read(cx).search_session().matcher;
        (matcher.current().map_or(0, |i| i + 1), matcher.len())
    }

    /// Selects the next (or previous) match and scrolls to it.
    pub fn step_search(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let range = if forward {
                state.next_search_match(cx)
            } else {
                state.previous_search_match(cx)
            };
            if let Some(range) = range {
                state.set_selected_range(range, cx);
            }
        });
        cx.notify();
    }

    pub fn replace_current(&mut self, with: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state
            .update(cx, |s, cx| s.replace_current_search_match(with, window, cx));
    }

    pub fn replace_all(&mut self, with: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state
            .update(cx, |s, cx| s.replace_all_search_matches(with, window, cx));
    }

    /// The selected text when it is on one line (to seed the find field).
    pub fn selected_single_line(&self, cx: &App) -> Option<String> {
        let state = self.state.read(cx);
        let text = state.selected_text().to_string();
        (!text.is_empty() && !text.contains('\n')).then_some(text)
    }

    // ----- multi-cursor -----

    /// Mod+D: with an empty selection, selects the word; otherwise adds the
    /// next occurrence of the selected text as another cursor.
    pub fn select_next_occurrence(&mut self, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let sels = state.selections();
            let Some((primary, _)) = sels.first().cloned() else {
                return;
            };
            if primary.is_empty() {
                if let Some(word) = word_at(&state.text().to_string(), primary.start) {
                    state.set_selected_range(word, cx);
                }
                return;
            }
            let text = state.text().to_string();
            let needle = &text[primary.clone()];
            let from = sels.iter().map(|(r, _)| r.end).max().unwrap_or(primary.end);
            let found = find_from(&text, needle, from)
                .into_iter()
                .chain(find_from(&text, needle, 0))
                .find(|r| !sels.iter().any(|(s, _)| s.start < r.end && r.start < s.end));
            if let Some(range) = found {
                state.add_selection(range, cx);
            }
        });
    }

    /// Mod+Shift+L: a cursor on every occurrence of the selection or word.
    pub fn select_all_occurrences(&mut self, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let text = state.text().to_string();
            let Some((primary, _)) = state.selections().first().cloned() else {
                return;
            };
            let range = if primary.is_empty() {
                match word_at(&text, primary.start) {
                    Some(word) => word,
                    None => return,
                }
            } else {
                primary
            };
            let all = occurrences(&text, &text[range.clone()]);
            if all.len() > 1 {
                state.set_selections(all.into_iter().map(|r| (r, false)).collect(), cx);
            }
        });
    }

    pub fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| s.select_all(window, cx));
    }

    /// Opens `Cut`/`Copy`/`Paste`/`Select all` on the focused editor.
    pub fn dispatch_edit(&self, action: EditAction, window: &mut Window, cx: &mut App) {
        self.focus(window, cx);
        match action {
            EditAction::Cut => window.dispatch_action(Box::new(gpui_base::input::Cut), cx),
            EditAction::Copy => window.dispatch_action(Box::new(gpui_base::input::Copy), cx),
            EditAction::Paste => window.dispatch_action(Box::new(gpui_base::input::Paste), cx),
            EditAction::SelectAll => {
                window.dispatch_action(Box::new(gpui_base::input::SelectAll), cx)
            }
        }
    }

    /// Applies the theme to the engine: colors, highlight styles, scrollbar.
    fn apply_theme(&mut self, cx: &mut Context<Self>) {
        let theme = cx.theme();
        let id = theme.id;
        let c = theme.colors.clone();
        {
            let tokens = &mut gpui_base::Theme::global_mut(cx).tokens.colors;
            tokens.foreground = c.text.default;
            tokens.background = c.surface.editor;
            tokens.surface = c.surface.editor;
            tokens.border = c.border.default;
            tokens.selection = c.text_selection;
            tokens.muted_foreground = c.text.muted;
            tokens.destructive = c.destructive.fg;
        }
        let style = InputEditorStyle {
            foreground: c.text.default,
            muted_foreground: c.text.muted,
            background: c.surface.editor,
            border: c.border.default,
            selection: c.text_selection,
            caret: c.text.accent,
            diagnostics: DiagnosticColors {
                error: c.destructive.fg,
                ..Default::default()
            },
            highlight_styles: Arc::new(syntax::Resolver(c.syntax)),
            editor_invisible: Some(c.border.default),
            editor_active_line: Some(c.ghost.hover),
            // Same surface as the text: the gutter is not a separate column.
            editor_gutter_background: None,
            fold_icon_renderer: Some(Rc::new(move |_, folded| {
                Icon::new(if folded {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                })
                .size(IconSize::Small)
                .color(TextColor::Muted)
                .into_any_element()
            })),
        };
        self.state.update(cx, |s, _| s.set_editor_style(style));
        self.applied_theme = Some(id);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

impl Render for CodeEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.applied_theme != Some(cx.theme().id) {
            self.apply_theme(cx);
        }
        let c = &cx.theme().colors;
        div()
            .key_context("CodeEditor")
            .size_full()
            .bg(c.surface.editor)
            .text_color(c.text.default)
            .font_family(crate::style::FONT_MONO)
            .text_size(TextRole::Code.size())
            // A little more air than the transcript's 18px code lines.
            .line_height(rems(1.25))
            .on_action(cx.listener(|_, _: &Save, _, cx| cx.emit(CodeEditorEvent::SaveRequested)))
            .on_action(cx.listener(|_, _: &Find, _, cx| {
                cx.emit(CodeEditorEvent::FindRequested { replace: false })
            }))
            .on_action(cx.listener(|_, _: &Replace, _, cx| {
                cx.emit(CodeEditorEvent::FindRequested { replace: true })
            }))
            .on_action(
                cx.listener(|_, _: &GoToLine, _, cx| cx.emit(CodeEditorEvent::GoToLineRequested)),
            )
            .on_action(
                cx.listener(|this, _: &SelectNextOccurrence, _, cx| {
                    this.select_next_occurrence(cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &SelectAllOccurrences, _, cx| {
                    this.select_all_occurrences(cx)
                }),
            )
            .on_action(cx.listener(|this, _: &Fold, _, cx| this.fold_at_cursor(true, cx)))
            .on_action(cx.listener(|this, _: &Unfold, _, cx| this.fold_at_cursor(false, cx)))
            .on_action(cx.listener(|this, _: &FoldAll, _, cx| this.fold_all(cx)))
            .on_action(cx.listener(|this, _: &UnfoldAll, _, cx| this.unfold_all(cx)))
            .child(Editor::new(&self.state))
    }
}

/// Whether `text` differs from the saved `baseline`. Lengths are compared
/// first, so typing never walks the document.
pub(crate) fn is_dirty(text: &Rope, baseline: &Rope) -> bool {
    text.len() != baseline.len() || text != baseline
}

/// Spaces or tabs, and the width, from the first indented lines.
pub(crate) fn detect_indent(text: &str) -> Indent {
    let mut min_spaces = usize::MAX;
    for line in text.lines().take(2000) {
        if line.starts_with('\t') {
            return Indent {
                hard_tabs: true,
                size: 4,
            };
        }
        let spaces = line.len() - line.trim_start_matches(' ').len();
        // Odd indents are comment continuation (` * text`), not nesting.
        if spaces > 0 && spaces % 2 == 0 && spaces < line.len() {
            min_spaces = min_spaces.min(spaces);
        }
    }
    Indent {
        hard_tabs: false,
        size: match min_spaces {
            2 => 2,
            8 => 8,
            _ => 4,
        },
    }
}

/// The 0-based row of byte `offset` in `text`.
pub fn row_of(text: &Rope, offset: usize) -> usize {
    text.offset_to_point(offset).row
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The word touching byte `offset`.
pub(crate) fn word_at(text: &str, offset: usize) -> Option<Range<usize>> {
    let before = text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_word(*c))
        .last()
        .map_or(offset, |(i, _)| i);
    let after = text[offset..]
        .char_indices()
        .take_while(|(_, c)| is_word(*c))
        .last()
        .map_or(offset, |(i, c)| offset + i + c.len_utf8());
    (before < after).then_some(before..after)
}

fn find_from(text: &str, needle: &str, from: usize) -> Option<Range<usize>> {
    let at = from + text.get(from..)?.find(needle)?;
    Some(at..at + needle.len())
}

pub(crate) fn occurrences(text: &str, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    text.match_indices(needle)
        .map(|(i, m)| i..i + m.len())
        .collect()
}
