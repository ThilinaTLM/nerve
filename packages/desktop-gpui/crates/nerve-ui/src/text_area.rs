//! `TextArea`: a multi-line, soft-wrapping plain-text editor with selection,
//! IME composition, clipboard, word movement, undo and auto-grow. Embedders
//! subscribe to [`TextAreaEvent`]; Enter submits and Shift+Enter inserts a
//! newline when `submit_on_enter` is set, and Mod+Enter always submits.
//!
//! For completion popups the owner can take over the navigation keys
//! ([`TextArea::set_intercept_navigation`]), edit around the caret
//! ([`TextArea::replace_range`]), anchor the popup on [`TextArea::caret_bounds`]
//! and colour tokens with [`TextArea::set_highlights`].

use std::ops::Range;
use std::path::PathBuf;

use gpui::{
    App, AvailableSpace, Bounds, ClipboardEntry, ClipboardItem, Context, CursorStyle, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, ExternalPaths, FocusHandle,
    Focusable, GlobalElementId, HighlightStyle, Hsla, ImageFormat, KeyBinding, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, Role,
    SharedString, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine,
    actions, div, fill, point, prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::theme::ActiveTheme;

actions!(
    text_area,
    [
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        Left,
        Right,
        Up,
        Down,
        WordLeft,
        WordRight,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordLeft,
        SelectWordRight,
        SelectAll,
        Home,
        End,
        SelectHome,
        SelectEnd,
        DocumentStart,
        DocumentEnd,
        Newline,
        Submit,
        /// Mod+Enter: submits regardless of `submit_on_enter`.
        ForceSubmit,
        Tab,
        Escape,
        Paste,
        Cut,
        Copy,
        Undo,
        Redo,
    ]
);

const KEY_CONTEXT: &str = "TextArea";

/// Word-movement keys: Option on macOS, Ctrl elsewhere.
#[cfg(target_os = "macos")]
const WORD: [&str; 6] = [
    "alt-backspace",
    "alt-delete",
    "alt-left",
    "alt-right",
    "alt-shift-left",
    "alt-shift-right",
];
#[cfg(not(target_os = "macos"))]
const WORD: [&str; 6] = [
    "ctrl-backspace",
    "ctrl-delete",
    "ctrl-left",
    "ctrl-right",
    "ctrl-shift-left",
    "ctrl-shift-right",
];

/// Registers the default key bindings. Call once at startup.
pub fn bind_keys(cx: &mut App) {
    let ctx = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, ctx),
        KeyBinding::new("shift-backspace", Backspace, ctx),
        KeyBinding::new("delete", Delete, ctx),
        KeyBinding::new(WORD[0], DeleteWordLeft, ctx),
        KeyBinding::new(WORD[1], DeleteWordRight, ctx),
        KeyBinding::new("left", Left, ctx),
        KeyBinding::new("right", Right, ctx),
        KeyBinding::new("up", Up, ctx),
        KeyBinding::new("down", Down, ctx),
        KeyBinding::new(WORD[2], WordLeft, ctx),
        KeyBinding::new(WORD[3], WordRight, ctx),
        KeyBinding::new("shift-left", SelectLeft, ctx),
        KeyBinding::new("shift-right", SelectRight, ctx),
        KeyBinding::new("shift-up", SelectUp, ctx),
        KeyBinding::new("shift-down", SelectDown, ctx),
        KeyBinding::new(WORD[4], SelectWordLeft, ctx),
        KeyBinding::new(WORD[5], SelectWordRight, ctx),
        KeyBinding::new(crate::secondary!("a"), SelectAll, ctx),
        KeyBinding::new("home", Home, ctx),
        KeyBinding::new("end", End, ctx),
        KeyBinding::new("shift-home", SelectHome, ctx),
        KeyBinding::new("shift-end", SelectEnd, ctx),
        KeyBinding::new(crate::secondary!("home"), DocumentStart, ctx),
        KeyBinding::new(crate::secondary!("end"), DocumentEnd, ctx),
        KeyBinding::new("enter", Submit, ctx),
        KeyBinding::new("shift-enter", Newline, ctx),
        KeyBinding::new(crate::secondary!("enter"), ForceSubmit, ctx),
        KeyBinding::new("tab", Tab, ctx),
        KeyBinding::new("escape", Escape, ctx),
        KeyBinding::new(crate::secondary!("v"), Paste, ctx),
        KeyBinding::new(crate::secondary!("c"), Copy, ctx),
        KeyBinding::new(crate::secondary!("x"), Cut, ctx),
        KeyBinding::new(crate::secondary!("z"), Undo, ctx),
        KeyBinding::new(crate::secondary!("shift-z"), Redo, ctx),
        KeyBinding::new("ctrl-y", Redo, ctx),
    ]);
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-left", Home, ctx),
            KeyBinding::new("cmd-right", End, ctx),
            KeyBinding::new("cmd-up", DocumentStart, ctx),
            KeyBinding::new("cmd-down", DocumentEnd, ctx),
        ]);
    }
}

/// A navigation key handed to the owner while it intercepts navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavKey {
    Up,
    Down,
    Enter,
    Tab,
    Escape,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextAreaEvent {
    Changed,
    /// Enter was pressed while `submit_on_enter` is set (or in single-line
    /// mode), or Mod+Enter was pressed.
    Submit,
    /// The caret moved (by typing, editing, the keyboard or the mouse).
    CursorMoved,
    /// A navigation key while [`TextArea::set_intercept_navigation`] is on;
    /// the editor did not handle it.
    Navigate(NavKey),
    /// Paste with an image on the clipboard; nothing was inserted.
    PasteImage {
        bytes: Vec<u8>,
        format: ImageFormat,
    },
    /// Files were dropped on the editor, or pasted without any text.
    DropPaths(Vec<PathBuf>),
}

#[derive(Clone)]
struct Snapshot {
    content: String,
    selection: Range<usize>,
}

/// The shaped text from the last paint, used for hit-testing and the IME.
struct Layout {
    /// One wrapped line per hard line, with its starting byte offset and top y.
    lines: Vec<(usize, Pixels, WrappedLine)>,
    line_height: Pixels,
    bounds: Bounds<Pixels>,
}

pub struct TextArea {
    focus_handle: FocusHandle,
    content: String,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    /// Remembered x for vertical movement.
    goal_x: Option<Pixels>,
    submit_on_enter: bool,
    single_line: bool,
    intercept_navigation: bool,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    /// The caret offset last reported, for [`TextAreaEvent::CursorMoved`].
    reported_cursor: usize,
    disabled: bool,
    is_selecting: bool,
    layout: Option<Layout>,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    /// Whether the last edit was plain typing, so consecutive keystrokes undo together.
    coalesce_typing: bool,
}

impl EventEmitter<TextAreaEvent> for TextArea {}

impl TextArea {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: String::new(),
            placeholder: SharedString::default(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            goal_x: None,
            submit_on_enter: false,
            single_line: false,
            intercept_navigation: false,
            highlights: Vec::new(),
            reported_cursor: 0,
            disabled: false,
            is_selecting: false,
            layout: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            coalesce_typing: false,
        }
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn submit_on_enter(mut self, submit: bool) -> Self {
        self.submit_on_enter = submit;
        self
    }

    /// A one-line field: newlines become spaces, Shift+Enter does nothing and
    /// Enter submits. The text still soft-wraps if it overflows.
    pub fn single_line(mut self, single_line: bool) -> Self {
        self.single_line = single_line;
        self
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    /// The caret's byte offset (the moving end of the selection).
    pub fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    /// The selected byte range (empty when there is only a caret).
    pub fn selected_range(&self) -> Range<usize> {
        self.selected_range.clone()
    }

    /// While on, Up, Down, Enter, Tab and Escape are not handled by the
    /// editor but emitted as [`TextAreaEvent::Navigate`], so the owner can
    /// drive a completion popup. Mod+Enter still submits.
    pub fn set_intercept_navigation(&mut self, intercept: bool) {
        self.intercept_navigation = intercept;
    }

    pub fn intercepts_navigation(&self) -> bool {
        self.intercept_navigation
    }

    /// Styles byte ranges of the text (e.g. @mentions, a leading /command).
    /// Ranges are clamped to the text, ones that split a character are
    /// ignored, and later entries win where they overlap. The ranges are not
    /// adjusted on edits: recompute them on [`TextAreaEvent::Changed`].
    pub fn set_highlights(
        &mut self,
        highlights: Vec<(Range<usize>, HighlightStyle)>,
        cx: &mut Context<Self>,
    ) {
        if highlights != self.highlights {
            self.highlights = highlights;
            cx.notify();
        }
    }

    /// Replaces `range` (byte offsets, clamped and snapped outwards to
    /// character boundaries) with `text` as one undoable edit and puts the
    /// caret after the inserted text.
    pub fn replace_range(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let range = snap_range(&self.content, range);
        self.replace(range, text, false, cx);
    }

    /// Inserts `text` at the caret, replacing the selection.
    pub fn insert_at_cursor(&mut self, text: &str, cx: &mut Context<Self>) {
        self.replace(self.selected_range.clone(), text, false, cx);
    }

    /// The caret's window-space bounds from the last paint, e.g. to anchor a
    /// completion popup. `None` before the first paint.
    pub fn caret_bounds(&self) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let offset = self.cursor_offset().min(self.content.len());
        let offset = if self.content.is_empty() { 0 } else { offset };
        let p = layout.position_for_offset(offset)?;
        Some(Bounds::new(
            layout.bounds.origin + p,
            size(px(1.5), layout.line_height),
        ))
    }

    pub fn is_empty(&self) -> bool {
        self.content.is_empty()
    }

    /// No-op (and no re-render) when unchanged, so owners can call it from render.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            cx.notify();
        }
    }

    /// No-op (and no re-render) when unchanged, so owners can call it from render.
    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let placeholder = placeholder.into();
        if self.placeholder != placeholder {
            self.placeholder = placeholder;
            cx.notify();
        }
    }

    /// Replaces the whole text (an undoable edit) and puts the cursor at the end.
    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.push_undo();
        self.content = text.into();
        let end = self.content.len();
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.marked_range = None;
        self.goal_x = None;
        cx.emit(TextAreaEvent::Changed);
        self.report_cursor(cx);
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.set_text("", cx);
    }

    /// Emits [`TextAreaEvent::CursorMoved`] if the caret moved since the last report.
    fn report_cursor(&mut self, cx: &mut Context<Self>) {
        let cursor = self.cursor_offset();
        if cursor != self.reported_cursor {
            self.reported_cursor = cursor;
            cx.emit(TextAreaEvent::CursorMoved);
        }
    }

    /// Emits `Navigate(key)` and returns true while navigation is intercepted.
    fn intercept(&mut self, key: NavKey, cx: &mut Context<Self>) -> bool {
        if self.intercept_navigation {
            cx.emit(TextAreaEvent::Navigate(key));
        }
        self.intercept_navigation
    }

    // ---- editing --------------------------------------------------------

    fn push_undo(&mut self) {
        self.undo_stack.push(Snapshot {
            content: self.content.clone(),
            selection: self.selected_range.clone(),
        });
        if self.undo_stack.len() > 200 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.coalesce_typing = false;
    }

    /// Replaces `range` with `text`, leaving the cursor after it.
    fn replace(&mut self, range: Range<usize>, text: &str, typing: bool, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let coalesce = typing
            && self.coalesce_typing
            && range.is_empty()
            && !text.contains(char::is_whitespace);
        if !coalesce {
            self.push_undo();
        }
        self.coalesce_typing = typing;
        let text = if self.single_line && text.contains('\n') {
            std::borrow::Cow::Owned(text.replace('\n', " "))
        } else {
            std::borrow::Cow::Borrowed(text)
        };
        self.content.replace_range(range.clone(), &text);
        let cursor = range.start + text.len();
        self.selected_range = cursor..cursor;
        self.selection_reversed = false;
        self.marked_range = None;
        self.goal_x = None;
        cx.emit(TextAreaEvent::Changed);
        self.report_cursor(cx);
        cx.notify();
    }

    fn restore(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        self.content = snapshot.content;
        self.selected_range = snapshot.selection;
        self.selection_reversed = false;
        self.marked_range = None;
        self.coalesce_typing = false;
        cx.emit(TextAreaEvent::Changed);
        self.report_cursor(cx);
        cx.notify();
    }

    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(snapshot) = self.undo_stack.pop() {
            self.redo_stack.push(Snapshot {
                content: self.content.clone(),
                selection: self.selected_range.clone(),
            });
            self.restore(snapshot, cx);
        }
    }

    fn redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(snapshot) = self.redo_stack.pop() {
            self.undo_stack.push(Snapshot {
                content: self.content.clone(),
                selection: self.selected_range.clone(),
            });
            self.restore(snapshot, cx);
        }
    }

    fn delete_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            let range = cursor.min(offset)..cursor.max(offset);
            if !range.is_empty() {
                self.replace(range, "", false, cx);
            }
        } else {
            self.replace(self.selected_range.clone(), "", false, cx);
        }
    }

    fn backspace(&mut self, _: &Backspace, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(previous_grapheme(&self.content, self.cursor_offset()), cx);
    }

    fn delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(next_grapheme(&self.content, self.cursor_offset()), cx);
    }

    fn delete_word_left(&mut self, _: &DeleteWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(previous_word_start(&self.content, self.cursor_offset()), cx);
    }

    fn delete_word_right(&mut self, _: &DeleteWordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(next_word_end(&self.content, self.cursor_offset()), cx);
    }

    fn newline(&mut self, _: &Newline, _: &mut Window, cx: &mut Context<Self>) {
        if !self.single_line {
            self.replace(self.selected_range.clone(), "\n", false, cx);
        }
    }

    fn submit(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        if self.intercept(NavKey::Enter, cx) {
            return;
        }
        if self.submit_on_enter || self.single_line {
            cx.emit(TextAreaEvent::Submit);
        } else {
            self.newline(&Newline, window, cx);
        }
    }

    fn force_submit(&mut self, _: &ForceSubmit, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(TextAreaEvent::Submit);
    }

    fn tab(&mut self, _: &Tab, _: &mut Window, cx: &mut Context<Self>) {
        if !self.intercept(NavKey::Tab, cx) {
            cx.propagate();
        }
    }

    fn escape(&mut self, _: &Escape, _: &mut Window, cx: &mut Context<Self>) {
        if !self.intercept(NavKey::Escape, cx) {
            cx.propagate();
        }
    }

    /// Images on the clipboard become [`TextAreaEvent::PasteImage`]; text is
    /// inserted; copied files without text become [`TextAreaEvent::DropPaths`].
    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let mut pasted_image = false;
        let mut text = String::new();
        let mut paths = Vec::new();
        for entry in item.into_entries() {
            match entry {
                ClipboardEntry::Image(image) => {
                    pasted_image = true;
                    cx.emit(TextAreaEvent::PasteImage {
                        bytes: image.bytes,
                        format: image.format,
                    });
                }
                ClipboardEntry::String(s) => text.push_str(s.text()),
                ClipboardEntry::ExternalPaths(p) => paths.extend(p.paths().iter().cloned()),
            }
        }
        if pasted_image {
            return;
        }
        if !text.is_empty() {
            let text = text.replace("\r\n", "\n");
            self.replace(self.selected_range.clone(), &text, false, cx);
        } else if !paths.is_empty() {
            cx.emit(TextAreaEvent::DropPaths(paths));
        }
    }

    fn on_drop_paths(&mut self, paths: &ExternalPaths, _: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled && !paths.paths().is_empty() {
            cx.emit(TextAreaEvent::DropPaths(paths.paths().to_vec()));
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            self.copy(&Copy, window, cx);
            self.replace(self.selected_range.clone(), "", false, cx);
        }
    }

    // ---- movement -------------------------------------------------------

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.coalesce_typing = false;
        self.report_cursor(cx);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset;
        } else {
            self.selected_range.end = offset;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.coalesce_typing = false;
        self.report_cursor(cx);
        cx.notify();
    }

    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        if self.selected_range.is_empty() {
            self.move_to(previous_grapheme(&self.content, self.cursor_offset()), cx);
        } else {
            self.move_to(self.selected_range.start, cx);
        }
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        if self.selected_range.is_empty() {
            self.move_to(next_grapheme(&self.content, self.cursor_offset()), cx);
        } else {
            self.move_to(self.selected_range.end, cx);
        }
    }

    fn word_left(&mut self, _: &WordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.move_to(previous_word_start(&self.content, self.cursor_offset()), cx);
    }

    fn word_right(&mut self, _: &WordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.move_to(next_word_end(&self.content, self.cursor_offset()), cx);
    }

    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.select_to(previous_grapheme(&self.content, self.cursor_offset()), cx);
    }

    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.select_to(next_grapheme(&self.content, self.cursor_offset()), cx);
    }

    fn select_word_left(&mut self, _: &SelectWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.select_to(previous_word_start(&self.content, self.cursor_offset()), cx);
    }

    fn select_word_right(&mut self, _: &SelectWordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.select_to(next_word_end(&self.content, self.cursor_offset()), cx);
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = 0..self.content.len();
        self.selection_reversed = false;
        self.report_cursor(cx);
        cx.notify();
    }

    fn home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.move_to(line_start(&self.content, self.cursor_offset()), cx);
    }

    fn end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.move_to(line_end(&self.content, self.cursor_offset()), cx);
    }

    fn select_home(&mut self, _: &SelectHome, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(line_start(&self.content, self.cursor_offset()), cx);
    }

    fn select_end(&mut self, _: &SelectEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(line_end(&self.content, self.cursor_offset()), cx);
    }

    fn document_start(&mut self, _: &DocumentStart, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, cx);
    }

    fn document_end(&mut self, _: &DocumentEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), cx);
    }

    /// The offset one visual row above (`rows = -1`) or below (`rows = 1`) the cursor.
    fn vertical_offset(&mut self, rows: f32) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        let position = layout.position_for_offset(self.cursor_offset())?;
        let x = *self.goal_x.get_or_insert(position.x);
        let y = position.y + layout.line_height * (rows + 0.5);
        if y < Pixels::ZERO {
            return Some(0);
        }
        Some(layout.offset_for_position(point(x, y), self.content.len()))
    }

    fn up(&mut self, _: &Up, _: &mut Window, cx: &mut Context<Self>) {
        if self.intercept(NavKey::Up, cx) {
            return;
        }
        if let Some(offset) = self.vertical_offset(-1.) {
            self.move_to(offset, cx);
        }
    }

    fn down(&mut self, _: &Down, _: &mut Window, cx: &mut Context<Self>) {
        if self.intercept(NavKey::Down, cx) {
            return;
        }
        if let Some(offset) = self.vertical_offset(1.) {
            self.move_to(offset, cx);
        }
    }

    fn select_up(&mut self, _: &SelectUp, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(offset) = self.vertical_offset(-1.) {
            self.select_to(offset, cx);
        }
    }

    fn select_down(&mut self, _: &SelectDown, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(offset) = self.vertical_offset(1.) {
            self.select_to(offset, cx);
        }
    }

    // ---- mouse ----------------------------------------------------------

    fn offset_for_mouse(&self, position: Point<Pixels>) -> usize {
        match &self.layout {
            Some(layout) => {
                let local = position - layout.bounds.origin;
                layout.offset_for_position(local, self.content.len())
            }
            None => self.content.len(),
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        self.goal_x = None;
        let offset = self.offset_for_mouse(event.position);
        if event.click_count >= 2 {
            let range = word_range_at(&self.content, offset);
            self.selected_range = range;
            self.selection_reversed = false;
            self.report_cursor(cx);
            cx.notify();
            return;
        }
        self.is_selecting = true;
        if event.modifiers.shift {
            self.select_to(offset, cx);
        } else {
            self.move_to(offset, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            self.select_to(self.offset_for_mouse(event.position), cx);
        }
    }
}

impl TextArea {
    /// The displayed text (the placeholder when empty) and its styled runs.
    fn display_runs(&self, window: &Window, placeholder_color: Hsla) -> (String, Vec<TextRun>) {
        let style = window.text_style();
        let is_placeholder = self.content.is_empty();
        let (text, color) = if is_placeholder {
            (self.placeholder.to_string(), placeholder_color)
        } else {
            (self.content.clone(), style.color)
        };
        let base = TextRun {
            len: text.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        if is_placeholder {
            return (text, vec![base]);
        }
        let runs = build_runs(&text, &base, &self.highlights, self.marked_range.as_ref());
        (text, runs)
    }
}

impl Layout {
    fn position_for_offset(&self, offset: usize) -> Option<Point<Pixels>> {
        let (start, top, line) = self
            .lines
            .iter()
            .rev()
            .find(|(start, _, _)| *start <= offset)?;
        let local = line.position_for_index(offset - start, self.line_height)?;
        Some(point(local.x, local.y + *top))
    }

    fn offset_for_position(&self, position: Point<Pixels>, len: usize) -> usize {
        if position.y < Pixels::ZERO {
            return 0;
        }
        for (start, top, line) in &self.lines {
            let height = line.size(self.line_height).height;
            if position.y < *top + height {
                let local = point(position.x.max(Pixels::ZERO), position.y - *top);
                let index = match line.closest_index_for_position(local, self.line_height) {
                    Ok(ix) | Err(ix) => ix,
                };
                // `min(len)` keeps a placeholder layout from yielding offsets.
                return (start + index.min(line.len())).min(len);
            }
        }
        len
    }
}

// ---- IME ---------------------------------------------------------------

impl EntityInputHandler for TextArea {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = range_from_utf16(&self.content, &range_utf16);
        actual_range.replace(range_to_utf16(&self.content, &range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: range_to_utf16(&self.content, &self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = range_from_utf16(&self.content, &range_utf16);
        self.selection_reversed = false;
        self.report_cursor(cx);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| range_to_utf16(&self.content, range))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| range_from_utf16(&self.content, r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.replace(range, new_text, true, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        let range = range_utf16
            .as_ref()
            .map(|r| range_from_utf16(&self.content, r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        if self.marked_range.is_none() {
            self.push_undo();
        }
        self.content.replace_range(range.clone(), new_text);
        self.marked_range =
            (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        let start_utf16 = offset_to_utf16(&self.content, range.start);
        let inserted_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|sel| {
                range_from_utf16(
                    &self.content,
                    &(start_utf16 + sel.start.min(inserted_utf16)
                        ..start_utf16 + sel.end.min(inserted_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;
        cx.emit(TextAreaEvent::Changed);
        self.report_cursor(cx);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let range = range_from_utf16(&self.content, &range_utf16);
        let start = layout.position_for_offset(range.start)?;
        let end = layout.position_for_offset(range.end)?;
        let end_x = if end.y == start.y { end.x } else { start.x };
        Some(Bounds::from_corners(
            bounds.origin + start,
            bounds.origin + point(end_x, start.y + layout.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let offset = self.offset_for_mouse(point);
        Some(offset_to_utf16(&self.content, offset))
    }
}

impl Focusable for TextArea {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextArea {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let drop_target = cx.theme().colors.drop_target;
        div()
            .id("text-area")
            .role(if self.single_line {
                Role::TextInput
            } else {
                Role::MultilineTextInput
            })
            .aria_label(self.placeholder.clone())
            .aria_placeholder(self.placeholder.clone())
            .aria_value(SharedString::from(self.content.clone()))
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .w_full()
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::document_start))
            .on_action(cx.listener(Self::document_end))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::force_submit))
            .on_action(cx.listener(Self::tab))
            .on_action(cx.listener(Self::escape))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(drop_target))
            .on_drop(cx.listener(Self::on_drop_paths))
            .child(TextAreaElement { input: cx.entity() })
    }
}

// ---- element -----------------------------------------------------------

struct TextAreaElement {
    input: Entity<TextArea>,
}

struct Prepaint {
    lines: Vec<(usize, Pixels, WrappedLine)>,
    line_height: Pixels,
    selection: Vec<PaintQuad>,
    cursor: Option<PaintQuad>,
}

fn shape(
    text: &str,
    runs: &[TextRun],
    font_size: Pixels,
    line_height: Pixels,
    wrap_width: Option<Pixels>,
    window: &mut Window,
) -> Vec<(usize, Pixels, WrappedLine)> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut top = Pixels::ZERO;
    for hard_line in text.split('\n') {
        let line_runs = slice_runs(runs, start..start + hard_line.len());
        let shaped = window
            .text_system()
            .shape_text(
                SharedString::from(hard_line.to_string()),
                font_size,
                &line_runs,
                wrap_width,
                None,
            )
            .ok()
            .and_then(|mut v| v.pop())
            .unwrap_or_default();
        let height = shaped.size(line_height).height.max(line_height);
        lines.push((start, top, shaped));
        top += height;
        start += hard_line.len() + 1;
    }
    lines
}

/// The runs covering `range` of the full text, re-based to start at zero.
fn slice_runs(runs: &[TextRun], range: Range<usize>) -> Vec<TextRun> {
    let mut out = Vec::new();
    let mut pos = 0;
    for run in runs {
        let run_range = pos..pos + run.len;
        pos += run.len;
        let start = run_range.start.max(range.start);
        let end = run_range.end.min(range.end);
        if start < end {
            out.push(TextRun {
                len: end - start,
                ..run.clone()
            });
        }
    }
    if out.is_empty()
        && let Some(first) = runs.first()
    {
        out.push(TextRun {
            len: 0,
            ..first.clone()
        });
    }
    out
}

impl Element for TextAreaElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let placeholder_color = cx.theme().colors.text.placeholder;
        let input = self.input.read(cx);
        let (text, runs) = input.display_runs(window, placeholder_color);
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = window.line_height();
        let mut layout_style = Style::default();
        layout_style.size.width = relative(1.).into();
        let layout_id =
            window.request_measured_layout(layout_style, move |known, available, window, _cx| {
                let width = known.width.or(match available.width {
                    AvailableSpace::Definite(w) => Some(w),
                    _ => None,
                });
                let lines = shape(&text, &runs, font_size, line_height, width, window);
                let height = lines
                    .last()
                    .map(|(_, top, line)| *top + line.size(line_height).height.max(line_height))
                    .unwrap_or(line_height);
                size(width.unwrap_or(Pixels::ZERO), height)
            });
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let theme_colors = cx.theme().colors.clone();
        let input = self.input.read(cx);
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = window.line_height();
        let is_placeholder = input.content.is_empty();
        let (text, runs) = input.display_runs(window, theme_colors.text.placeholder);
        let lines = shape(
            &text,
            &runs,
            font_size,
            line_height,
            Some(bounds.size.width),
            window,
        );
        let layout = Layout {
            lines,
            line_height,
            bounds,
        };

        let focused = input.focus_handle.is_focused(window);
        let mut selection = Vec::new();
        let mut cursor = None;
        if !input.selected_range.is_empty() && !is_placeholder {
            let range = input.selected_range.clone();
            if let (Some(a), Some(b)) = (
                layout.position_for_offset(range.start),
                layout.position_for_offset(range.end),
            ) {
                let rect = |x0: Pixels, x1: Pixels, y: Pixels, h: Pixels| {
                    fill(
                        Bounds::from_corners(
                            bounds.origin + point(x0, y),
                            bounds.origin + point(x1, y + h),
                        ),
                        theme_colors.text_selection,
                    )
                };
                if a.y == b.y {
                    selection.push(rect(a.x, b.x, a.y, line_height));
                } else {
                    selection.push(rect(a.x, bounds.size.width, a.y, line_height));
                    if b.y > a.y + line_height {
                        selection.push(rect(
                            Pixels::ZERO,
                            bounds.size.width,
                            a.y + line_height,
                            b.y - a.y - line_height,
                        ));
                    }
                    selection.push(rect(Pixels::ZERO, b.x, b.y, line_height));
                }
            }
        } else if focused {
            let offset = if is_placeholder {
                0
            } else {
                input.cursor_offset()
            };
            if let Some(p) = layout.position_for_offset(offset) {
                cursor = Some(fill(
                    Bounds::new(bounds.origin + p, size(px(1.5), line_height)),
                    theme_colors.text.accent,
                ));
            }
        }
        Prepaint {
            lines: layout.lines,
            line_height,
            selection,
            cursor,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        for (_, top, line) in &prepaint.lines {
            let _ = line.paint_background(
                bounds.origin + point(Pixels::ZERO, *top),
                prepaint.line_height,
                TextAlign::Left,
                Some(bounds),
                window,
                cx,
            );
        }
        for quad in prepaint.selection.drain(..) {
            window.paint_quad(quad);
        }
        for (_, top, line) in &prepaint.lines {
            let _ = line.paint(
                bounds.origin + point(Pixels::ZERO, *top),
                prepaint.line_height,
                TextAlign::Left,
                Some(bounds),
                window,
                cx,
            );
        }
        if let Some(cursor) = prepaint.cursor.take() {
            window.paint_quad(cursor);
        }
        let lines = std::mem::take(&mut prepaint.lines);
        let line_height = prepaint.line_height;
        self.input.update(cx, |input, _| {
            input.layout = Some(Layout {
                lines,
                line_height,
                bounds,
            });
        });
    }
}

/// Splits `text` into runs of `base` with `highlights` applied (later ones
/// win) and the IME `marked` range underlined. Ranges past the end or
/// splitting a character are ignored.
fn build_runs(
    text: &str,
    base: &TextRun,
    highlights: &[(Range<usize>, HighlightStyle)],
    marked: Option<&Range<usize>>,
) -> Vec<TextRun> {
    let valid = |r: &Range<usize>| {
        r.start < r.end
            && r.end <= text.len()
            && text.is_char_boundary(r.start)
            && text.is_char_boundary(r.end)
    };
    let highlights: Vec<_> = highlights.iter().filter(|(r, _)| valid(r)).collect();
    let marked = marked.filter(|r| valid(r));
    let mut bounds = vec![0, text.len()];
    for (range, _) in &highlights {
        bounds.extend([range.start, range.end]);
    }
    if let Some(range) = marked {
        bounds.extend([range.start, range.end]);
    }
    bounds.sort_unstable();
    bounds.dedup();
    let covers = |r: &Range<usize>, start: usize| r.start <= start && start < r.end;
    let mut runs: Vec<TextRun> = Vec::new();
    for pair in bounds.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let mut run = TextRun {
            len: end - start,
            ..base.clone()
        };
        for (range, style) in &highlights {
            if covers(range, start) {
                apply_highlight(&mut run, style);
            }
        }
        if marked.is_some_and(|r| covers(r, start)) {
            run.underline = Some(UnderlineStyle {
                color: Some(run.color),
                thickness: px(1.),
                wavy: false,
            });
        }
        match runs.last_mut() {
            Some(last) if same_style(last, &run) => last.len += run.len,
            _ => runs.push(run),
        }
    }
    if runs.is_empty() {
        runs.push(TextRun {
            len: 0,
            ..base.clone()
        });
    }
    runs
}

fn apply_highlight(run: &mut TextRun, style: &HighlightStyle) {
    if let Some(color) = style.color {
        run.color = color;
    }
    if let Some(weight) = style.font_weight {
        run.font.weight = weight;
    }
    if let Some(font_style) = style.font_style {
        run.font.style = font_style;
    }
    if let Some(background) = style.background_color {
        run.background_color = Some(background);
    }
    if let Some(underline) = style.underline {
        run.underline = Some(underline);
    }
    if let Some(strikethrough) = style.strikethrough {
        run.strikethrough = Some(strikethrough);
    }
    if let Some(fade) = style.fade_out {
        run.color.fade_out(fade);
    }
}

fn same_style(a: &TextRun, b: &TextRun) -> bool {
    a.font == b.font
        && a.color == b.color
        && a.background_color == b.background_color
        && a.underline == b.underline
        && a.strikethrough == b.strikethrough
}

/// Clamps `range` to `text` and widens it to character boundaries.
fn snap_range(text: &str, range: Range<usize>) -> Range<usize> {
    let mut end = range.end.min(text.len());
    let mut start = range.start.min(end);
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    while !text.is_char_boundary(end) {
        end += 1;
    }
    start..end
}

// ---- text helpers ------------------------------------------------------

fn previous_grapheme(text: &str, offset: usize) -> usize {
    text.grapheme_indices(true)
        .rev()
        .find_map(|(ix, _)| (ix < offset).then_some(ix))
        .unwrap_or(0)
}

fn next_grapheme(text: &str, offset: usize) -> usize {
    text.grapheme_indices(true)
        .find_map(|(ix, _)| (ix > offset).then_some(ix))
        .unwrap_or(text.len())
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Start of the word before `offset`, skipping whitespace first.
fn previous_word_start(text: &str, offset: usize) -> usize {
    let before = &text[..offset];
    let mut chars = before.char_indices().rev().peekable();
    while let Some((_, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else {
            break;
        }
    }
    let Some(&(_, first)) = chars.peek() else {
        return 0;
    };
    let word = is_word_char(first);
    let mut start = 0;
    for (ix, c) in chars {
        if is_word_char(c) != word || c.is_whitespace() {
            start = ix + c.len_utf8();
            break;
        }
    }
    start
}

/// End of the word after `offset`, skipping whitespace first.
fn next_word_end(text: &str, offset: usize) -> usize {
    let mut chars = text[offset..].char_indices().peekable();
    while let Some((_, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else {
            break;
        }
    }
    let Some(&(_, first)) = chars.peek() else {
        return text.len();
    };
    let word = is_word_char(first);
    for (ix, c) in chars {
        if is_word_char(c) != word || c.is_whitespace() {
            return offset + ix;
        }
    }
    text.len()
}

fn word_range_at(text: &str, offset: usize) -> Range<usize> {
    for (start, word) in text.split_word_bound_indices() {
        let end = start + word.len();
        if offset >= start && offset < end || offset == end && end == text.len() {
            return start..end;
        }
    }
    offset..offset
}

fn line_start(text: &str, offset: usize) -> usize {
    text[..offset].rfind('\n').map(|ix| ix + 1).unwrap_or(0)
}

fn line_end(text: &str, offset: usize) -> usize {
    text[offset..]
        .find('\n')
        .map(|ix| offset + ix)
        .unwrap_or(text.len())
}

fn offset_from_utf16(text: &str, offset: usize) -> usize {
    let mut utf8 = 0;
    let mut utf16 = 0;
    for c in text.chars() {
        if utf16 >= offset {
            break;
        }
        utf16 += c.len_utf16();
        utf8 += c.len_utf8();
    }
    utf8
}

fn offset_to_utf16(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].encode_utf16().count()
}

fn range_to_utf16(text: &str, range: &Range<usize>) -> Range<usize> {
    offset_to_utf16(text, range.start)..offset_to_utf16(text, range.end)
}

fn range_from_utf16(text: &str, range: &Range<usize>) -> Range<usize> {
    offset_from_utf16(text, range.start)..offset_from_utf16(text, range.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_movement_skips_whitespace_and_punctuation_groups() {
        let text = "fn  main() {}";
        assert_eq!(next_word_end(text, 0), 2);
        assert_eq!(next_word_end(text, 2), 8);
        assert_eq!(next_word_end(text, 8), 10);
        assert_eq!(previous_word_start(text, 8), 4);
        assert_eq!(previous_word_start(text, 4), 0);
        assert_eq!(previous_word_start(text, 0), 0);
    }

    #[test]
    fn lines_and_graphemes() {
        let text = "ab\ncé🙂\n";
        // Bytes: a b \n c é(2) 🙂(4) \n
        assert_eq!(line_start(text, 6), 3);
        assert_eq!(line_end(text, 3), 10);
        assert_eq!(next_grapheme(text, 4), 6);
        assert_eq!(next_grapheme(text, 6), 10);
        assert_eq!(previous_grapheme(text, 10), 6);
    }

    #[test]
    fn utf16_round_trip() {
        let text = "e🙂漢";
        assert_eq!(offset_to_utf16(text, text.len()), 4);
        assert_eq!(range_from_utf16(text, &(1..3)), 1..5);
        assert_eq!(range_to_utf16(text, &(1..5)), 1..3);
    }

    #[test]
    fn slices_runs_per_line() {
        let font = gpui::font("Outfit");
        let run = |len| TextRun {
            len,
            font: font.clone(),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let sliced = slice_runs(&[run(3), run(4), run(5)], 2..9);
        assert_eq!(
            sliced.iter().map(|r| r.len).collect::<Vec<_>>(),
            vec![1, 4, 2]
        );
    }

    #[test]
    fn builds_runs_from_highlights_and_marked_text() {
        let base = TextRun {
            len: 0,
            font: gpui::font("Outfit"),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let red = HighlightStyle {
            color: Some(gpui::red()),
            ..Default::default()
        };
        let bg = HighlightStyle {
            background_color: Some(gpui::blue()),
            ..Default::default()
        };
        let text = "/cmd hi @file é";
        // Overlapping highlights, one invalid (splits é), one past the end.
        let runs = build_runs(
            text,
            &base,
            &[(0..4, red), (2..13, bg), (14..15, red), (10..99, red)],
            Some(&(5..7)),
        );
        let lens: Vec<_> = runs.iter().map(|r| r.len).collect();
        assert_eq!(lens, vec![2, 2, 1, 2, 6, 3]);
        assert_eq!(lens.iter().sum::<usize>(), text.len());
        assert_eq!(runs[0].color, gpui::red());
        assert_eq!(runs[1].background_color, Some(gpui::blue()));
        assert_eq!(runs[1].color, gpui::red());
        assert!(runs[3].underline.is_some());
        assert_eq!(runs[5].background_color, None);
        // Empty text keeps one empty run for shaping.
        assert_eq!(build_runs("", &base, &[], None).len(), 1);
    }

    #[test]
    fn snaps_ranges_to_char_boundaries() {
        let text = "aé🙂";
        assert_eq!(snap_range(text, 2..4), 1..7);
        assert_eq!(snap_range(text, 5..99), 3..7);
        let (start, end) = (9, 3);
        assert_eq!(snap_range(text, start..end), 3..3);
    }
}
