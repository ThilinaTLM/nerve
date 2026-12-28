//! A code editor: [`CodeEditor`] wraps the `gpui-base` editing engine so the
//! rest of the app never imports it. Colors and font come from the theme,
//! highlighting from a [`CodeSyntax`] the app supplies, and the chrome
//! (find, go to line, save) lives in [`CodeEditorPane`] as floating items.
//!
//! The engine handles typing, undo/redo, multi-cursor (Alt+click, Ctrl+Alt+
//! Up/Down), auto-indent, bracket closing, tab/shift-tab, soft wrap, folding
//! and plain-text search. This module adds Mod+D / Mod+Shift+L, dirty tracking
//! against a saved baseline, cursor readouts and the shortcuts below.

mod brackets;
mod comment;
mod pane;
use crate::search;
mod syntax;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use crate::platform::Platform;
use gpui::prelude::*;
use gpui::{
    Action, App, Context, Edges, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, Render, SharedString, Subscription,
    Window, actions, div, px, rems,
};
use gpui_base::input::{
    DiagnosticColors, Editor, EditorState, InputEditorStyle, InputEvent, InputHitArea, Position,
    RangeDecoration, RangeDecorationCollection, RangeDecorationStyle, RopeExt as _, TabSize,
};
use regex::Regex;

pub use gpui_base::input::Rope;
pub use pane::{CodeEditorPane, MoreGroup, MoreItem, PaneEvent};
pub use search::SearchOptions;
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
        ToggleComment,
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
            if Platform::current().is_mac() {
                "cmd-alt-f"
            } else {
                "ctrl-h"
            },
            Replace,
            ctx,
        ),
        KeyBinding::new(
            if Platform::current().is_mac() {
                "cmd-g"
            } else {
                "ctrl-g"
            },
            GoToLine,
            ctx,
        ),
        KeyBinding::new(crate::secondary!("/"), ToggleComment, ctx),
        KeyBinding::new(crate::secondary!("d"), SelectNextOccurrence, ctx),
        KeyBinding::new(crate::secondary!("shift-l"), SelectAllOccurrences, ctx),
        KeyBinding::new(crate::secondary!("shift-["), Fold, ctx),
        KeyBinding::new(crate::secondary!("shift-]"), Unfold, ctx),
        // Layouts that report the shifted character as the key.
        KeyBinding::new(crate::secondary!("{"), Fold, ctx),
        KeyBinding::new(crate::secondary!("}"), Unfold, ctx),
        KeyBinding::new(
            if Platform::current().is_mac() {
                "cmd-alt-["
            } else {
                "ctrl-alt-["
            },
            FoldAll,
            ctx,
        ),
        KeyBinding::new(
            if Platform::current().is_mac() {
                "cmd-alt-]"
            } else {
                "ctrl-alt-]"
            },
            UnfoldAll,
            ctx,
        ),
    ]);
}

/// What a [`CodeEditor`] reports. The file tab listens to these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeEditorEvent {
    /// The text changed, or the document was replaced (the dirty state may
    /// have changed too: read [`CodeEditor::is_dirty`]).
    Changed,
    /// The cursor, selections or their count changed: what a status bar
    /// shows. Read the rest with [`CodeEditor::status_info`].
    CursorMoved {
        /// 1-based.
        line: usize,
        /// 1-based, in characters.
        column: usize,
        selections: usize,
    },
    /// The editor gained (`true`) or lost (`false`) keyboard focus, for
    /// saving on focus loss. Moving focus into the pane's own find or go-to
    /// fields reports a loss too; the owner decides whether that counts.
    FocusChanged(bool),
    /// Mod+S.
    SaveRequested,
    /// Mod+F (`replace: false`) or the replace shortcut.
    FindRequested { replace: bool },
    /// The go-to-line shortcut.
    GoToLineRequested,
}

/// Where the cursor is.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::Crlf => "CRLF",
        }
    }
}

/// Everything the shell's status bar shows about the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusInfo {
    /// 1-based line and column of the primary cursor.
    pub line: usize,
    pub column: usize,
    /// Number of cursors (selections), 1 or more.
    pub selections: usize,
    /// Selected characters over all selections.
    pub selected_chars: usize,
    /// Lines in the document.
    pub lines: usize,
    pub indent: Indent,
    pub line_ending: LineEnding,
    /// "Rust", "TypeScript", "Plain Text".
    pub language: &'static str,
}

/// The display name of a syntax language name.
pub fn language_label(language: &str) -> &'static str {
    match language {
        "rust" => "Rust",
        "typescript" => "TypeScript",
        "tsx" => "TSX",
        "javascript" => "JavaScript",
        "python" => "Python",
        "go" => "Go",
        "toml" => "TOML",
        "json" => "JSON",
        "yaml" => "YAML",
        "markdown" => "Markdown",
        "css" => "CSS",
        "html" => "HTML",
        "bash" => "Shell",
        "xml" => "XML",
        "diff" => "Diff",
        _ => "Plain Text",
    }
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
    /// Drawn as a field of a dialog.
    as_field: bool,
    last_cursor: Option<CursorInfo>,
    search: SearchState,
    /// Highlight the other occurrences of the selected text.
    highlight_occurrences: bool,
    /// The selection the occurrence highlights were computed for.
    occurrences_key: Option<Range<usize>>,
    marks: Option<Marks>,
    /// `(cursor, length)` the bracket pair was computed for.
    bracket_key: Option<(usize, usize)>,
    /// The pointer is over the gutter: fold chevrons show on every foldable
    /// line (always on folded ones).
    gutter_hover: Rc<Cell<bool>>,
    _subscriptions: Vec<Subscription>,
}

/// The find state the owner drives through `set_search` and friends.
#[derive(Default)]
struct SearchState {
    active: bool,
    query: String,
    options: SearchOptions,
    regex: Option<Regex>,
    error: Option<String>,
    matches: Vec<Range<usize>>,
}

/// Decoration layers: search matches, the current match, bracket pair.
struct Marks {
    matches: RangeDecorationCollection,
    current: RangeDecorationCollection,
    brackets: RangeDecorationCollection,
    occurrences: RangeDecorationCollection,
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
        // Keep the line numbers off the pane's left edge: a 3-digit line
        // fills the gutter's fixed minimum width, so without an inset its
        // first digit clips against the frame.
        state.update(cx, |state, _| {
            state.set_editor_paddings(Edges {
                left: px(8.),
                ..Default::default()
            });
        });
        let focus = state.read(cx).focus_handle(cx);
        let subscriptions = vec![
            cx.subscribe(&state, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.refresh_dirty(cx);
                    this.refresh_search(cx);
                    this.occurrences_key = None;
                    this.refresh_occurrences(cx);
                    cx.emit(CodeEditorEvent::Changed);
                }
            }),
            // The engine notifies on every cursor move and scroll; report
            // the ones that change what a status bar shows.
            cx.observe(&state, |this, _, cx| {
                let info = this.cursor_info(cx);
                if this.last_cursor.as_ref() != Some(&info) {
                    let event = CodeEditorEvent::CursorMoved {
                        line: info.line,
                        column: info.column,
                        selections: info.cursors,
                    };
                    this.last_cursor = Some(info);
                    this.refresh_current_match(cx);
                    cx.emit(event);
                }
                this.refresh_brackets(cx);
                this.refresh_occurrences(cx);
            }),
            cx.on_focus_in(&focus, window, |_, _, cx| {
                cx.emit(CodeEditorEvent::FocusChanged(true))
            }),
            cx.on_focus_out(&focus, window, |_, _, _, cx| {
                cx.emit(CodeEditorEvent::FocusChanged(false))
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
            as_field: false,
            last_cursor: None,
            search: SearchState::default(),
            highlight_occurrences: false,
            occurrences_key: None,
            marks: None,
            bracket_key: None,
            gutter_hover: Rc::new(Cell::new(false)),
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
        self.bracket_key = None;
        self.refresh_search(cx);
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

    /// `baseline` (the text as it was when the save started: [`Self::rope`])
    /// is what is on disk now. Edits typed while the save ran stay dirty.
    pub fn mark_saved(&mut self, baseline: Rope, cx: &mut Context<Self>) {
        self.baseline = baseline;
        self.refresh_dirty(cx);
        cx.emit(CodeEditorEvent::Changed);
    }

    /// Replaces a clean buffer with `text` after the file changed on disk,
    /// keeping the scroll position and the cursor's line and column. `text`
    /// becomes the saved baseline; undo history and folds restart. Language,
    /// indentation and line endings are detected again.
    pub fn set_text_preserving_view(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (scroll, row, column) = {
            let state = self.state.read(cx);
            let rope = state.text();
            let row = rope.offset_to_point(state.cursor()).row;
            let column = state.cursor() - rope.line_start_offset(row);
            (state.scroll_offset(), row, column)
        };
        self.indent = detect_indent(text);
        self.crlf = text.contains("\r\n");
        let indent = self.indent;
        self.state.update(cx, |state, cx| {
            state.set_tab_size(
                TabSize {
                    tab_size: indent.size,
                    hard_tabs: indent.hard_tabs,
                },
                cx,
            );
            state.set_value(text.to_string(), window, cx);
            state.set_folding(true, window, cx);
            let rope = state.text();
            let row = row.min(rope.lines_len().saturating_sub(1));
            let start = rope.line_start_offset(row);
            let end = rope.line_end_offset(row);
            let at = (start + column).min(end);
            // `set_selected_range` clips to a character boundary.
            state.set_selected_range(at..at, cx);
            state.set_scroll_offset(scroll, cx);
        });
        self.baseline = self.state.read(cx).text().clone();
        self.dirty = false;
        self.last_cursor = None;
        self.bracket_key = None;
        self.refresh_search(cx);
        cx.emit(CodeEditorEvent::Changed);
        cx.notify();
    }

    /// Everything a status bar shows.
    pub fn status_info(&self, cx: &App) -> StatusInfo {
        let info = self.cursor_info(cx);
        StatusInfo {
            line: info.line,
            column: info.column,
            selections: info.cursors,
            selected_chars: info.selected,
            lines: info.lines,
            indent: self.indent,
            line_ending: if self.crlf {
                LineEnding::Crlf
            } else {
                LineEnding::Lf
            },
            language: language_label(&self.language),
        }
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

    /// `(can fold, can unfold)` for the block starting on the cursor line.
    pub fn block_folding(&self, cx: &App) -> (bool, bool) {
        let state = self.state.read(cx);
        let row = state.text().offset_to_point(state.cursor()).row;
        let Some(fold) = state.fold_candidates().iter().find(|f| f.start_line == row) else {
            return (false, false);
        };
        // A fold keeps its first and last line: it is folded when both are
        // painted and the line after the first is not.
        let folded = fold.end_line > row + 1
            && state.row_bounds(row).is_some()
            && state.row_bounds(fold.end_line).is_some()
            && state.row_bounds(row + 1).is_none();
        (!folded, folded)
    }

    /// Folds (or unfolds) the block starting on the cursor line.
    pub fn fold_block(&mut self, fold: bool, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let row = state.text().offset_to_point(state.cursor()).row;
            state.set_folded(row, fold, cx);
        });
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

    /// Starts or updates the search: highlights every match of `query` and
    /// counts them. An invalid regular expression has no matches and sets
    /// [`Self::search_error`]. An empty query clears the highlights.
    pub fn set_search(&mut self, query: &str, options: SearchOptions, cx: &mut Context<Self>) {
        self.search.active = true;
        self.search.query = query.to_string();
        self.search.options = options;
        self.refresh_search(cx);
    }

    /// Ends the search and clears its highlights.
    pub fn close_search(&mut self, cx: &mut Context<Self>) {
        self.search = SearchState::default();
        self.paint_matches(cx);
    }

    /// The regex syntax error of the current query, if it has one.
    pub fn search_error(&self) -> Option<&str> {
        self.search.error.as_deref()
    }

    /// `(current 1-based, total)`; current is 0 when the selection is not a
    /// match. Totals stop at 20,000.
    pub fn search_counts(&self, cx: &App) -> (usize, usize) {
        let current = self.current_match(cx).map_or(0, |i| i + 1);
        (current, self.search.matches.len())
    }

    fn current_match(&self, cx: &App) -> Option<usize> {
        let selection = self.state.read(cx).selections().first()?.0.clone();
        self.search
            .matches
            .binary_search_by_key(&selection.start, |m| m.start)
            .ok()
            .filter(|&i| self.search.matches[i].end == selection.end)
    }

    /// Recomputes the matches against the current text.
    fn refresh_search(&mut self, cx: &mut Context<Self>) {
        if !self.search.active {
            return;
        }
        self.search.matches.clear();
        self.search.error = None;
        self.search.regex = None;
        if !self.search.query.is_empty() {
            match search::compile(&self.search.query, self.search.options) {
                Ok(re) => {
                    let text = self.state.read(cx).text().to_string();
                    self.search.matches = search::find_all(&text, &re);
                    self.search.regex = Some(re);
                }
                Err(error) => self.search.error = Some(error),
            }
        }
        self.paint_matches(cx);
        cx.notify();
    }

    fn refresh_current_match(&mut self, cx: &mut Context<Self>) {
        if self.search.active {
            self.paint_matches(cx);
        }
    }

    /// Selects the first match at or after the selection start (while typing
    /// the query, so the match under the cursor stays put).
    pub fn select_first_match(&mut self, cx: &mut Context<Self>) {
        let start = self
            .state
            .read(cx)
            .selections()
            .first()
            .map_or(0, |(r, _)| r.start);
        let m = &self.search.matches;
        let at = m.partition_point(|r| r.start < start);
        if let Some(range) = m.get(at).or(m.first()).cloned() {
            self.select_range_visibly(range, cx);
        }
    }

    /// Selects the next (or previous) match, wrapping, and scrolls to it.
    pub fn step_search(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some((selection, _)) = self.state.read(cx).selections().first().cloned() else {
            return;
        };
        let m = &self.search.matches;
        let found = if forward {
            let at = m.partition_point(|r| r.start < selection.end);
            m.get(at).or(m.first())
        } else {
            let at = m.partition_point(|r| r.start < selection.start);
            at.checked_sub(1).and_then(|i| m.get(i)).or(m.last())
        };
        if let Some(range) = found.cloned() {
            self.select_range_visibly(range, cx);
        }
    }

    fn select_range_visibly(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let row = state.text().offset_to_point(range.start).row;
            state.unfold_at(Position::new(row as u32, 0), cx);
            state.set_selected_range(range, cx);
        });
        cx.notify();
    }

    /// Replaces the selected match (expanding `$1` in a regex search) and
    /// selects the next one.
    pub fn replace_current(&mut self, with: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let Some(index) = self.current_match(cx) else {
            self.step_search(true, cx);
            return;
        };
        let Some(re) = self.search.regex.clone() else {
            return;
        };
        let range = self.search.matches[index].clone();
        let text = self.state.read(cx).text().to_string();
        let new = search::replacement_for(&re, &text, &range, with, self.search.options);
        self.state.update(cx, |state, cx| {
            state.set_selected_range(range.clone(), cx);
            state.replace(new.clone(), window, cx);
            state.set_selected_range(range.start + new.len()..range.start + new.len(), cx);
        });
        self.refresh_search(cx);
        self.step_search(true, cx);
    }

    /// Replaces every match in one undo step. The scroll position stays.
    pub fn replace_all(&mut self, with: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let Some(re) = self.search.regex.clone() else {
            return;
        };
        let text = self.state.read(cx).text().to_string();
        let new = search::replace_all(&text, &re, with, self.search.options);
        if new == text {
            return;
        }
        self.state.update(cx, |state, cx| {
            let scroll = state.scroll_offset();
            let cursor = state.cursor().min(new.len());
            state.replace_all(new.clone(), window, cx);
            state.set_selected_range(cursor..cursor, cx);
            state.set_scroll_offset(scroll, cx);
        });
        self.refresh_search(cx);
    }

    /// The selected text when it is on one line (to seed the find field).
    pub fn selected_single_line(&self, cx: &App) -> Option<String> {
        let state = self.state.read(cx);
        let text = state.selected_text().to_string();
        (!text.is_empty() && !text.contains('\n')).then_some(text)
    }

    fn ensure_marks(&mut self, cx: &mut Context<Self>) -> Marks {
        if self.marks.is_none() {
            let marks = self.state.update(cx, |state, cx| Marks {
                matches: state.create_range_decorations_collection(Vec::new(), cx),
                current: state.create_range_decorations_collection(Vec::new(), cx),
                brackets: state.create_range_decorations_collection(Vec::new(), cx),
                occurrences: state.create_range_decorations_collection(Vec::new(), cx),
            });
            self.marks = Some(marks);
        }
        let m = self.marks.as_ref().expect("just created");
        Marks {
            matches: m.matches.clone(),
            current: m.current.clone(),
            brackets: m.brackets.clone(),
            occurrences: m.occurrences.clone(),
        }
    }

    fn paint_matches(&mut self, cx: &mut Context<Self>) {
        if self.marks.is_none() && self.search.matches.is_empty() {
            return;
        }
        let marks = self.ensure_marks(cx);
        let accent = cx.theme().colors.text.accent;
        let fill = |range: Range<usize>, alpha: f32| {
            RangeDecoration::new(range)
                .with_style(RangeDecorationStyle::Fill)
                .with_color(accent.opacity(alpha))
        };
        marks.matches.set(
            self.search
                .matches
                .iter()
                .map(|r| fill(r.clone(), 0.22))
                .collect(),
            cx,
        );
        let current = self
            .current_match(cx)
            .map(|i| fill(self.search.matches[i].clone(), 0.5));
        marks.current.set(current.into_iter().collect(), cx);
    }

    // ----- occurrences -----

    pub fn highlight_occurrences(&self) -> bool {
        self.highlight_occurrences
    }

    pub fn set_highlight_occurrences(&mut self, highlight: bool, cx: &mut Context<Self>) {
        self.highlight_occurrences = highlight;
        self.occurrences_key = None;
        self.refresh_occurrences(cx);
        cx.notify();
    }

    fn refresh_occurrences(&mut self, cx: &mut Context<Self>) {
        let selection = self.highlight_occurrences.then(|| {
            let state = self.state.read(cx);
            let selections = state.selections();
            match selections.as_slice() {
                [(range, _)] => range.clone(),
                _ => 0..0,
            }
        });
        let selection = selection.filter(|range| !range.is_empty());
        if self.occurrences_key == selection {
            return;
        }
        self.occurrences_key = selection.clone();
        let found = selection.map_or_else(Vec::new, |selection| {
            let text = self.state.read(cx).text().to_string();
            other_occurrences(&text, selection)
        });
        if found.is_empty() && self.marks.is_none() {
            return;
        }
        let marks = self.ensure_marks(cx);
        let color = cx.theme().colors.text.accent.opacity(0.18);
        marks.occurrences.set(
            found
                .into_iter()
                .map(|range| {
                    RangeDecoration::new(range)
                        .with_style(RangeDecorationStyle::Fill)
                        .with_color(color)
                })
                .collect(),
            cx,
        );
    }

    // ----- brackets -----

    /// Highlights the bracket pair at the cursor.
    fn refresh_brackets(&mut self, cx: &mut Context<Self>) {
        let (cursor, len) = {
            let state = self.state.read(cx);
            (state.cursor(), state.text().len())
        };
        if self.bracket_key == Some((cursor, len)) {
            return;
        }
        self.bracket_key = Some((cursor, len));
        let pair = {
            let state = self.state.read(cx);
            let text = state.text();
            let has_selection = state.selections().iter().any(|(r, _)| !r.is_empty());
            if has_selection || len == 0 {
                None
            } else {
                // A window of lines around the cursor keeps long files cheap.
                let row = text.offset_to_point(cursor).row;
                let last = text.lines_len().saturating_sub(1);
                let from = text.line_start_offset(row.saturating_sub(800));
                let to = text.line_end_offset((row + 800).min(last));
                let window = text.slice(from..to).to_string();
                brackets::matching_pair(&window, cursor - from).map(|(a, b)| (a + from, b + from))
            }
        };
        if pair.is_none() && self.marks.is_none() {
            return;
        }
        let marks = self.ensure_marks(cx);
        let color = cx.theme().colors.text.accent.opacity(0.3);
        marks.brackets.set(
            pair.into_iter()
                .flat_map(|(a, b)| [a, b])
                .map(|at| {
                    RangeDecoration::new(at..at + 1)
                        .with_style(RangeDecorationStyle::Fill)
                        .with_color(color)
                })
                .collect(),
            cx,
        );
    }

    // ----- comments -----

    /// Mod+/: comments or uncomments the lines the selections touch, with the
    /// language's comment syntax. Does nothing for languages without one.
    pub fn toggle_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(syntax) = comment::comment_syntax(&self.language) else {
            return;
        };
        if self.read_only {
            return;
        }
        self.state.update(cx, |state, cx| {
            let text = state.text();
            let selections = state.selections();
            // Whole-line blocks per selection; a selection ending at a line
            // start leaves that line out.
            let mut blocks: Vec<Range<usize>> = Vec::new();
            for (range, _) in &selections {
                let first = text.offset_to_point(range.start).row;
                let mut last = text.offset_to_point(range.end).row;
                if range.end > range.start
                    && range.end == text.line_start_offset(last)
                    && last > first
                {
                    last -= 1;
                }
                let block =
                    text.line_start_offset(first)..(text.line_end_offset(last) + 1).min(text.len());
                match blocks.last_mut() {
                    Some(prev) if block.start < prev.end => prev.end = prev.end.max(block.end),
                    _ => blocks.push(block),
                }
            }
            let whole = text.to_string();
            let mut edits: Vec<(Range<usize>, String)> = blocks
                .iter()
                .map(|b| (b.clone(), comment::toggle(&whole[b.clone()], syntax)))
                .filter(|(b, new)| whole[b.clone()] != *new)
                .collect();
            if edits.is_empty() {
                return;
            }
            let single = selections.len() == 1 && edits.len() == 1;
            let (first_range, first_new) = edits[0].clone();
            let cursor = state.cursor();
            // Bottom to top, so the offsets of earlier blocks stay valid.
            edits.reverse();
            for (range, new) in edits {
                state.set_selected_range(range, cx);
                state.replace(new, window, cx);
            }
            if single {
                let delta = first_new.len() as isize - first_range.len() as isize;
                let selection = selections[0].0.clone();
                if selection.is_empty() {
                    let at = ((cursor as isize + delta).max(first_range.start as isize)) as usize;
                    state.set_selected_range(at..at, cx);
                } else {
                    let end = (selection.end as isize + delta).max(first_range.start as isize);
                    state.set_selected_range(
                        selection.start.min(first_range.start + first_new.len())..end as usize,
                        cx,
                    );
                }
            } else {
                state.set_selected_range(first_range.start..first_range.start, cx);
            }
        });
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

    /// Gives the editor the background of a text field in a dialog.
    pub fn set_as_field(&mut self, cx: &mut Context<Self>) {
        self.as_field = true;
        self.applied_theme = None;
        cx.notify();
    }

    fn background(&self, cx: &App) -> gpui::Hsla {
        let surface = &cx.theme().colors.surface;
        if self.as_field {
            // Opaque, because the gutter covers text that scrolls under it.
            surface.elevated.blend(surface.field)
        } else {
            surface.editor
        }
    }

    /// Applies the theme to the engine: colors, highlight styles, scrollbar.
    fn apply_theme(&mut self, cx: &mut Context<Self>) {
        let theme = cx.theme();
        let id = theme.id;
        let c = theme.colors.clone();
        let background = self.background(cx);
        {
            let tokens = &mut gpui_base::Theme::global_mut(cx).tokens.colors;
            tokens.foreground = c.text.default;
            tokens.background = background;
            tokens.surface = background;
            tokens.border = c.border.default;
            tokens.selection = c.text_selection;
            tokens.muted_foreground = c.text.muted;
            tokens.destructive = c.destructive.fg;
        }
        let hover = self.gutter_hover.clone();
        let style = InputEditorStyle {
            foreground: c.text.default,
            muted_foreground: c.text.muted,
            background,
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
                // Folded lines always show their chevron; the others only
                // while the pointer is over the gutter (as in CodeMirror).
                let icon = Icon::new(if folded {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                })
                .size(IconSize::Small)
                .color(TextColor::Muted);
                if folded || hover.get() {
                    icon.into_any_element()
                } else {
                    div().into_any_element()
                }
            })),
        };
        let chip_fill = c.element.hover;
        let chip_text = c.text.muted;
        self.state.update(cx, |s, cx| {
            s.set_editor_style(style);
            // The "…" chip after a folded line; clicking it unfolds.
            s.set_fold_placeholder_renderer(
                Some(Rc::new(move |_| {
                    div()
                        .mx_1()
                        .px_1()
                        .h(px(16.))
                        .flex()
                        .items_center()
                        .rounded(px(4.))
                        .bg(chip_fill)
                        .text_color(chip_text)
                        .child("…")
                        .into_any_element()
                })),
                cx,
            );
        });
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

/// Passes a text field's editing action on to the engine, under its own name.
fn forward_edit_actions<E: InteractiveElement>(element: E) -> E {
    use crate::text_area as field;
    use gpui_base::input as engine;
    fn forward<From: Action, E: InteractiveElement>(element: E, to: impl Action) -> E {
        element.on_action(move |_: &From, window, cx| window.dispatch_action(to.boxed_clone(), cx))
    }
    let element = forward::<field::Undo, _>(element, engine::Undo);
    let element = forward::<field::Redo, _>(element, engine::Redo);
    let element = forward::<field::Cut, _>(element, engine::Cut);
    let element = forward::<field::Copy, _>(element, engine::Copy);
    let element = forward::<field::Paste, _>(element, engine::Paste);
    forward::<field::SelectAll, _>(element, engine::SelectAll)
}

impl Render for CodeEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
        if self.applied_theme != Some(cx.theme().id) {
            self.apply_theme(cx);
        }
        let c = &cx.theme().colors;
        div()
            .id("code-editor")
            .key_context("CodeEditor")
            // The macOS Edit menu names the text fields' actions.
            .map(forward_edit_actions)
            .relative()
            .size_full()
            // In the capture phase: the editor keeps the press to itself.
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, window, _| {
                if event.button == MouseButton::Left && !this.read_only {
                    crate::phone::open_keyboard(window);
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let over = matches!(
                    this.state
                        .read(cx)
                        .hit_test(event.position)
                        .map(|hit| hit.area),
                    Some(InputHitArea::Gutter { .. })
                );
                if this.gutter_hover.replace(over) != over {
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered && this.gutter_hover.replace(false) {
                    cx.notify();
                }
            }))
            .size_full()
            .bg(self.background(cx))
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
            .on_action(
                cx.listener(|this, _: &ToggleComment, window, cx| this.toggle_comment(window, cx)),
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

/// The matches of the selected text outside the selection, with CodeMirror's
/// limits: a selection of at most 200 characters, and nothing at all when
/// there are more than 100 matches.
fn other_occurrences(text: &str, selection: Range<usize>) -> Vec<Range<usize>> {
    const MAX_LENGTH: usize = 200;
    const MAX_MATCHES: usize = 100;
    let needle = &text[selection.clone()];
    if needle.chars().count() > MAX_LENGTH {
        return Vec::new();
    }
    let found: Vec<_> = text
        .match_indices(needle)
        .map(|(at, found)| at..at + found.len())
        .filter(|m| m.end <= selection.start || m.start >= selection.end)
        .take(MAX_MATCHES + 1)
        .collect();
    if found.len() > MAX_MATCHES {
        return Vec::new();
    }
    found
}

pub(crate) fn occurrences(text: &str, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    text.match_indices(needle)
        .map(|(i, m)| i..i + m.len())
        .collect()
}
