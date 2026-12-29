//! `TextArea`: a multi-line, soft-wrapping plain-text editor with selection,
//! IME composition, clipboard, word movement, undo and auto-grow. Embedders
//! subscribe to [`TextAreaEvent`]; Enter submits and Shift+Enter inserts a
//! newline when `submit_on_enter` is set, and Mod+Enter always submits.
//!
//! A right-click opens the editing menu (`menu.rs`).
//!
//! For completion popups the owner can take over the navigation keys
//! ([`TextArea::set_intercept_navigation`]), edit around the caret
//! ([`TextArea::replace_range`]), anchor the popup on [`TextArea::caret_bounds`]
//! and colour tokens with [`TextArea::set_highlights`].
//!
//! Ranges can show as chips ([`Atom`]s, e.g. `@path` mentions): an owner
//! sets an [`AtomRecognizer`], which runs over pasted, inserted and loaded
//! text (not over typing, so a half-typed mention stays text). Atoms follow
//! edits, come back with undo, and the caret and deletion skip them whole.

mod menu;

use std::ops::Range;
use std::path::PathBuf;

use crate::platform::Platform;
use gpui::{
    App, AvailableSpace, Bounds, ClipboardEntry, ClipboardItem, Context, CursorStyle, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, ExternalPaths, FocusHandle,
    Focusable, GlobalElementId, HighlightStyle, Hsla, ImageFormat, KeyBinding, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, Role,
    SharedString, Style, TextAlign, TextRun, TransformationMatrix, UTF16Selection, UnderlineStyle,
    Window, WrappedLine, actions, div, fill, point, prelude::*, px, quad, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::text_atoms::{self, Atom, AtomRecognizer, DisplayMap, ICON_SLOT};
use crate::text_units::{line_end, line_start, sentence_range_at, word_range_at};
use crate::theme::ActiveTheme;

pub(crate) use self::menu::menu_contains;
pub use self::menu::{EditingMenu, OwnerEntries};

actions!(
    text_area,
    [
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        /// Cmd+Backspace on macOS.
        DeleteToLineStart,
        /// Cmd+Delete and Ctrl+K on macOS.
        DeleteToLineEnd,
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
        SelectDocumentStart,
        SelectDocumentEnd,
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
        /// Shift+F10 or the Menu key: opens the editing menu.
        OpenMenu,
    ]
);

const KEY_CONTEXT: &str = "TextArea";

thread_local! {
    /// A drag that started in a field is selecting its text.
    static SELECTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the mouse is selecting text in a field, so that a view around the
/// field leaves the drag to it.
pub fn is_selecting() -> bool {
    SELECTING.get()
}

/// Word-movement keys: Option on macOS, Ctrl elsewhere.
fn word_keys() -> [&'static str; 6] {
    if Platform::current().is_mac() {
        [
            "alt-backspace",
            "alt-delete",
            "alt-left",
            "alt-right",
            "alt-shift-left",
            "alt-shift-right",
        ]
    } else {
        [
            "ctrl-backspace",
            "ctrl-delete",
            "ctrl-left",
            "ctrl-right",
            "ctrl-shift-left",
            "ctrl-shift-right",
        ]
    }
}

/// Registers the default key bindings. Call once at startup.
pub fn bind_keys(cx: &mut App) {
    let word = word_keys();
    let ctx = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, ctx),
        KeyBinding::new("shift-backspace", Backspace, ctx),
        KeyBinding::new("delete", Delete, ctx),
        KeyBinding::new(word[0], DeleteWordLeft, ctx),
        KeyBinding::new(word[1], DeleteWordRight, ctx),
        KeyBinding::new("left", Left, ctx),
        KeyBinding::new("right", Right, ctx),
        KeyBinding::new("up", Up, ctx),
        KeyBinding::new("down", Down, ctx),
        KeyBinding::new(word[2], WordLeft, ctx),
        KeyBinding::new(word[3], WordRight, ctx),
        KeyBinding::new("shift-left", SelectLeft, ctx),
        KeyBinding::new("shift-right", SelectRight, ctx),
        KeyBinding::new("shift-up", SelectUp, ctx),
        KeyBinding::new("shift-down", SelectDown, ctx),
        KeyBinding::new(word[4], SelectWordLeft, ctx),
        KeyBinding::new(word[5], SelectWordRight, ctx),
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
        KeyBinding::new("shift-f10", OpenMenu, ctx),
        // The Menu key, as the desktop and a browser call it.
        KeyBinding::new("menu", OpenMenu, ctx),
        KeyBinding::new("contextmenu", OpenMenu, ctx),
    ]);
    if Platform::current().is_mac() {
        cx.bind_keys([
            KeyBinding::new("cmd-left", Home, ctx),
            KeyBinding::new("cmd-right", End, ctx),
            KeyBinding::new("cmd-up", DocumentStart, ctx),
            KeyBinding::new("cmd-down", DocumentEnd, ctx),
            KeyBinding::new("cmd-shift-left", SelectHome, ctx),
            KeyBinding::new("cmd-shift-right", SelectEnd, ctx),
            KeyBinding::new("cmd-shift-up", SelectDocumentStart, ctx),
            KeyBinding::new("cmd-shift-down", SelectDocumentEnd, ctx),
            KeyBinding::new("cmd-backspace", DeleteToLineStart, ctx),
            KeyBinding::new("cmd-delete", DeleteToLineEnd, ctx),
            // The Emacs keys of every Mac text field.
            KeyBinding::new("ctrl-a", Home, ctx),
            KeyBinding::new("ctrl-e", End, ctx),
            KeyBinding::new("ctrl-f", Right, ctx),
            KeyBinding::new("ctrl-b", Left, ctx),
            KeyBinding::new("ctrl-n", Down, ctx),
            KeyBinding::new("ctrl-p", Up, ctx),
            KeyBinding::new("ctrl-d", Delete, ctx),
            KeyBinding::new("ctrl-h", Backspace, ctx),
            KeyBinding::new("ctrl-k", DeleteToLineEnd, ctx),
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
    /// Shift+Enter in a single-line field (which has no newline to insert).
    SubmitBackward,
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
    /// The caret moved or the text changed and the editor has been laid out
    /// since: an owner that scrolls the editor should bring
    /// [`TextArea::caret_bounds`] into view.
    RevealCaret,
}

/// What an edit is, for undo grouping and chip recognition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edit {
    /// Typing and IME input: grouped for undo, never chipped.
    Typing,
    /// Paste and programmatic inserts: mentions in them become chips.
    Insert,
    Delete,
    Other,
}

#[derive(Clone)]
struct Snapshot {
    content: String,
    selection: Range<usize>,
    atoms: Vec<Atom>,
}

/// The shaped text from the last paint, used for hit-testing and the IME.
/// Lines hold the display string (atoms as chips); the methods take and
/// return text offsets.
struct Layout {
    /// One wrapped line per hard line, with its starting display offset and top y.
    lines: Vec<(usize, Pixels, WrappedLine)>,
    line_height: Pixels,
    bounds: Bounds<Pixels>,
    map: DisplayMap,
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
    /// Chips, sorted and non-overlapping.
    atoms: Vec<Atom>,
    recognizer: Option<AtomRecognizer>,
    /// The caret offset last reported, for [`TextAreaEvent::CursorMoved`].
    reported_cursor: usize,
    disabled: bool,
    /// A password field: bullets on screen, nothing to copy or read out.
    masked: bool,
    /// The accessible name, when the placeholder does not say it.
    name: Option<SharedString>,
    is_selecting: bool,
    /// What a double, triple or quadruple click selected, and its click
    /// count: a drag from there extends by the same unit.
    pressed_unit: Option<(Range<usize>, usize)>,
    /// The word a long press selected, while the finger is down.
    long_press: Option<Range<usize>>,
    layout: Option<Layout>,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    /// Whether the last edit was plain typing, so consecutive keystrokes undo together.
    coalesce_typing: bool,
    /// A chip anchored between two characters that is not part of the text
    /// (the dictation chip): an atom with an empty range at its offset.
    inline_chip: Option<Atom>,
    /// The caret moved since the last paint; paint then emits `RevealCaret`.
    reveal_pending: bool,
    menu: Option<menu::Menu>,
    menu_entries: Option<menu::OwnerEntries>,
    menu_focus: FocusHandle,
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
            atoms: Vec::new(),
            recognizer: None,
            reported_cursor: 0,
            disabled: false,
            masked: false,
            name: None,
            is_selecting: false,
            pressed_unit: None,
            long_press: None,
            layout: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            coalesce_typing: false,
            inline_chip: None,
            reveal_pending: false,
            menu: None,
            menu_entries: None,
            menu_focus: cx.focus_handle(),
        }
    }

    /// Names the field for assistive technology.
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn set_accessible_name(&mut self, name: impl Into<SharedString>, cx: &mut Context<Self>) {
        let name = Some(name.into());
        if self.name != name {
            self.name = name;
            cx.notify();
        }
    }

    /// Makes Tab and Shift+Tab reach the field, as in a form.
    pub fn tab_stop(mut self) -> Self {
        self.focus_handle = self.focus_handle.tab_stop(true);
        self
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

    /// Shows the text as bullets and keeps it out of the clipboard and the
    /// accessibility tree.
    pub fn set_masked(&mut self, masked: bool, cx: &mut Context<Self>) {
        if self.masked != masked {
            self.masked = masked;
            cx.notify();
        }
    }

    pub fn masked(&self) -> bool {
        self.masked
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

    /// The selected text, unless there is only a caret or the text is masked.
    pub fn selected_text(&self) -> Option<&str> {
        (!self.masked && !self.selected_range.is_empty())
            .then(|| &self.content[self.selected_range.clone()])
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

    /// Finds chips in pasted, inserted and loaded text; the current text is
    /// recognised again.
    pub fn set_atom_recognizer(&mut self, recognizer: AtomRecognizer, cx: &mut Context<Self>) {
        self.recognizer = Some(recognizer);
        self.atoms = self.recognize(&self.content, 0);
        cx.notify();
    }

    /// The chips over the text.
    pub fn atoms(&self) -> &[Atom] {
        &self.atoms
    }

    /// Replaces `range` (byte offsets, clamped and snapped outwards to
    /// character boundaries) with `text` as one undoable edit and puts the
    /// caret after the inserted text. Mentions in `text` become chips.
    pub fn replace_range(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let range = snap_range(&self.content, range);
        self.replace(range, text, Edit::Insert, cx);
    }

    /// [`Self::replace_range`] as if typed: nothing becomes a chip (a token
    /// still being completed, e.g. a folder whose contents come next).
    pub fn replace_range_as_typed(
        &mut self,
        range: Range<usize>,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        let range = snap_range(&self.content, range);
        self.replace(range, text, Edit::Other, cx);
    }

    /// Inserts `text` at the caret, replacing the selection. Mentions in
    /// `text` become chips.
    pub fn insert_at_cursor(&mut self, text: &str, cx: &mut Context<Self>) {
        self.replace(self.selected_range.clone(), text, Edit::Insert, cx);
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

    /// Shows `chip` (its range is ignored) at the byte `offset`, replacing any
    /// earlier one. It is not part of the text: edits before it move it, and
    /// the text around it is untouched.
    pub fn set_inline_chip(&mut self, offset: usize, mut chip: Atom, cx: &mut Context<Self>) {
        let offset = clamp_to_boundary(&self.content, offset);
        chip.range = offset..offset;
        self.inline_chip = Some(chip);
        cx.notify();
    }

    /// Changes the label of the inline chip, if any.
    pub fn set_inline_chip_label(
        &mut self,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let label = label.into();
        if let Some(chip) = &mut self.inline_chip
            && chip.label != label
        {
            chip.label = label;
            cx.notify();
        }
    }

    /// Where the inline chip currently is.
    pub fn inline_chip_offset(&self) -> Option<usize> {
        self.inline_chip.as_ref().map(|c| c.range.start)
    }

    /// Removes the inline chip and returns where it was.
    pub fn remove_inline_chip(&mut self, cx: &mut Context<Self>) -> Option<usize> {
        let chip = self.inline_chip.take()?;
        cx.notify();
        Some(chip.range.start)
    }

    /// Removes the inline chip and inserts `text` where it was (as a paste:
    /// mentions become chips). The caret stays on its text, or follows the
    /// inserted text when it was at the chip. `None` without a chip.
    pub fn replace_inline_chip(&mut self, text: &str, cx: &mut Context<Self>) -> Option<()> {
        let at = self.remove_inline_chip(cx)?;
        let selection = self.selected_range.clone();
        self.replace(at..at, text, Edit::Insert, cx);
        let shift = |o: usize| if o >= at { o + text.len() } else { o };
        self.selected_range = shift(selection.start)..shift(selection.end);
        self.report_cursor(cx);
        // Text inserted elsewhere must not scroll the editor to the caret.
        self.reveal_pending = selection.end == at;
        Some(())
    }

    /// The chips to lay out: the atoms plus the inline chip, in order.
    fn display_atoms(&self) -> std::borrow::Cow<'_, [Atom]> {
        let Some(chip) = &self.inline_chip else {
            return std::borrow::Cow::Borrowed(&self.atoms);
        };
        let mut at = chip.range.start.min(self.content.len());
        // Never inside an atom (e.g. after an undo).
        if let Some(a) = self
            .atoms
            .iter()
            .find(|a| a.range.start < at && at < a.range.end)
        {
            at = a.range.start;
        }
        let mut atoms = self.atoms.clone();
        let ix = atoms.partition_point(|a| a.range.start < at);
        atoms.insert(
            ix,
            Atom {
                range: at..at,
                ..chip.clone()
            },
        );
        std::borrow::Cow::Owned(atoms)
    }

    /// Nothing to show but the placeholder.
    fn shows_placeholder(&self) -> bool {
        self.content.is_empty() && self.inline_chip.is_none()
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
        self.atoms = self.recognize(&self.content, 0);
        self.clamp_inline_chip();
        let end = self.content.len();
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.marked_range = None;
        self.goal_x = None;
        cx.emit(TextAreaEvent::Changed);
        self.report_cursor(cx);
        cx.notify();
    }

    /// Swaps in another document (e.g. the next conversation's draft): the
    /// text is replaced without an undo step, and the history is cleared so
    /// undo cannot bring back the previous document.
    pub fn load_document(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.inline_chip = None;
        self.set_text(text, cx);
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn focus_handle_ref(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Selects the whole text (e.g. a title opened for renaming).
    pub fn select_all_text(&mut self, cx: &mut Context<Self>) {
        self.selected_range = 0..self.content.len();
        self.selection_reversed = false;
        self.report_cursor(cx);
        cx.notify();
    }

    /// Selects the byte `range` (clamped to the text), e.g. a file name's
    /// stem for renaming.
    pub fn select_range(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let end = range.end.min(self.content.len());
        self.selected_range = range.start.min(end)..end;
        self.selection_reversed = false;
        self.report_cursor(cx);
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.set_text("", cx);
    }

    /// Emits [`TextAreaEvent::CursorMoved`] if the caret moved since the last report.
    fn report_cursor(&mut self, cx: &mut Context<Self>) {
        self.reveal_pending = true;
        // Any edit or movement ends the menu; its owner restores the focus.
        self.menu = None;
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
        self.undo_stack.push(self.snapshot());
        if self.undo_stack.len() > 200 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.coalesce_typing = false;
    }

    /// Moves the inline chip over an edit that replaced `range` with
    /// `inserted` bytes; an edit across it leaves it at the edit's start.
    fn map_inline_chip(&mut self, range: &Range<usize>, inserted: usize) {
        if let Some(chip) = &mut self.inline_chip {
            let at = map_anchor(chip.range.start, range, inserted);
            chip.range = at..at;
        }
    }

    fn clamp_inline_chip(&mut self) {
        let content = &self.content;
        if let Some(chip) = &mut self.inline_chip {
            let at = clamp_to_boundary(content, chip.range.start);
            chip.range = at..at;
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            content: self.content.clone(),
            selection: self.selected_range.clone(),
            atoms: self.atoms.clone(),
        }
    }

    /// Atoms the recognizer finds in `text`, shifted by `base`.
    fn recognize(&self, text: &str, base: usize) -> Vec<Atom> {
        let Some(recognizer) = &self.recognizer else {
            return Vec::new();
        };
        let mut atoms = Vec::new();
        text_atoms::add(&mut atoms, recognizer(text), base);
        text_atoms::sanitize(&self.content, atoms)
    }

    /// Replaces `range` with `text`, leaving the cursor after it.
    fn replace(&mut self, range: Range<usize>, text: &str, edit: Edit, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let typing = edit == Edit::Typing;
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
        text_atoms::map_through_edit(&mut self.atoms, &range, text.len());
        self.map_inline_chip(&range, text.len());
        let cursor = range.start + text.len();
        if edit == Edit::Insert && !text.is_empty() {
            let span = text_atoms::token_span(&self.content, range.start..cursor);
            let found = self.recognize(&self.content[span.clone()], span.start);
            text_atoms::add(&mut self.atoms, found, 0);
        }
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
        self.atoms = snapshot.atoms;
        self.clamp_inline_chip();
        self.selection_reversed = false;
        self.marked_range = None;
        self.coalesce_typing = false;
        cx.emit(TextAreaEvent::Changed);
        self.report_cursor(cx);
        cx.notify();
    }

    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        if let Some(snapshot) = self.undo_stack.pop() {
            self.redo_stack.push(self.snapshot());
            self.restore(snapshot, cx);
        }
    }

    fn redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        if let Some(snapshot) = self.redo_stack.pop() {
            self.undo_stack.push(self.snapshot());
            self.restore(snapshot, cx);
        }
    }

    fn delete_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            let range = cursor.min(offset)..cursor.max(offset);
            if !range.is_empty() {
                self.replace(range, "", Edit::Delete, cx);
            }
        } else {
            self.replace(self.selected_range.clone(), "", Edit::Delete, cx);
        }
    }

    fn backspace(&mut self, _: &Backspace, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(self.previous_stop(self.cursor_offset()), cx);
    }

    fn delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(self.next_stop(self.cursor_offset()), cx);
    }

    fn delete_word_left(&mut self, _: &DeleteWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(self.word_left_stop(), cx);
    }

    fn delete_word_right(&mut self, _: &DeleteWordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_to(self.word_right_stop(), cx);
    }

    /// To the start of the line; at the start, the line break before it.
    fn delete_to_line_start(
        &mut self,
        _: &DeleteToLineStart,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cursor = self.cursor_offset();
        let start = line_start(&self.content, cursor);
        let target = if start == cursor {
            self.previous_stop(cursor)
        } else {
            start
        };
        self.delete_to(target, cx);
    }

    /// To the end of the line; at the end, the line break after it.
    fn delete_to_line_end(&mut self, _: &DeleteToLineEnd, _: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.cursor_offset();
        let end = line_end(&self.content, cursor);
        let target = if end == cursor {
            self.next_stop(cursor)
        } else {
            end
        };
        self.delete_to(target, cx);
    }

    fn newline(&mut self, _: &Newline, _: &mut Window, cx: &mut Context<Self>) {
        if self.single_line {
            cx.emit(TextAreaEvent::SubmitBackward);
        } else {
            self.replace(self.selected_range.clone(), "\n", Edit::Other, cx);
        }
    }

    fn submit(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        if self.intercept(NavKey::Enter, cx) {
            return;
        }
        // An on-screen keyboard has no Shift+Enter for a new line.
        let newline = crate::phone::touch_sizes() && !self.single_line;
        if (self.submit_on_enter && !newline) || self.single_line {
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

    fn escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_menu(window, cx) {
            return;
        }
        if !self.intercept(NavKey::Escape, cx) {
            cx.propagate();
        }
    }

    /// Images on the clipboard become [`TextAreaEvent::PasteImage`]; text is
    /// inserted; copied files without text become [`TextAreaEvent::DropPaths`].
    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = cx.read_from_clipboard() {
            self.paste_item(item, cx);
        }
    }

    fn paste_item(&mut self, item: ClipboardItem, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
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
            self.replace(self.selected_range.clone(), &text, Edit::Insert, cx);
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
        if !self.selected_range.is_empty() && !self.masked {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() && !self.masked {
            self.copy(&Copy, window, cx);
            self.replace(self.selected_range.clone(), "", Edit::Delete, cx);
        }
    }

    // ---- movement -------------------------------------------------------

    fn previous_stop(&self, offset: usize) -> usize {
        text_atoms::previous_stop(
            &self.atoms,
            offset,
            previous_grapheme(&self.content, offset),
        )
    }

    fn next_stop(&self, offset: usize) -> usize {
        text_atoms::next_stop(&self.atoms, offset, next_grapheme(&self.content, offset))
    }

    fn word_left_stop(&self) -> usize {
        let target = previous_word_start(&self.content, self.cursor_offset());
        self.snap_out(target..target).start
    }

    fn word_right_stop(&self) -> usize {
        let target = next_word_end(&self.content, self.cursor_offset());
        self.snap_out(target..target).end
    }

    fn snap_out(&self, range: Range<usize>) -> Range<usize> {
        text_atoms::snap_out(&self.atoms, range)
    }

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
            self.move_to(self.previous_stop(self.cursor_offset()), cx);
        } else {
            self.move_to(self.selected_range.start, cx);
        }
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        if self.selected_range.is_empty() {
            self.move_to(self.next_stop(self.cursor_offset()), cx);
        } else {
            self.move_to(self.selected_range.end, cx);
        }
    }

    fn word_left(&mut self, _: &WordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.move_to(self.word_left_stop(), cx);
    }

    fn word_right(&mut self, _: &WordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.move_to(self.word_right_stop(), cx);
    }

    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.select_to(self.previous_stop(self.cursor_offset()), cx);
    }

    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.select_to(self.next_stop(self.cursor_offset()), cx);
    }

    fn select_word_left(&mut self, _: &SelectWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.select_to(self.word_left_stop(), cx);
    }

    fn select_word_right(&mut self, _: &SelectWordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.select_to(self.word_right_stop(), cx);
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

    fn select_document_start(
        &mut self,
        _: &SelectDocumentStart,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.goal_x = None;
        self.select_to(0, cx);
    }

    fn select_document_end(
        &mut self,
        _: &SelectDocumentEnd,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.goal_x = None;
        self.select_to(self.content.len(), cx);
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
        if !self.disabled {
            crate::phone::open_keyboard(window);
        }
        self.goal_x = None;
        let offset = self.offset_for_mouse(event.position);
        self.is_selecting = true;
        SELECTING.set(true);
        self.pressed_unit = None;
        if event.click_count >= 2 {
            let unit = self.unit_at(offset, event.click_count);
            self.pressed_unit = Some((unit.clone(), event.click_count));
            self.selected_range = unit;
            self.selection_reversed = false;
            self.report_cursor(cx);
            cx.notify();
            return;
        }
        if event.modifiers.shift {
            self.select_to(offset, cx);
        } else {
            self.move_to(offset, cx);
        }
    }

    /// What `clicks` clicks at `offset` select: a word, a sentence, then the
    /// paragraph.
    fn unit_at(&self, offset: usize, clicks: usize) -> Range<usize> {
        self.snap_out(match clicks {
            2 => word_range_at(&self.content, offset),
            3 => sentence_range_at(&self.content, offset),
            _ => line_start(&self.content, offset)..line_end(&self.content, offset),
        })
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        if self.is_selecting {
            SELECTING.set(false);
        }
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_selecting {
            return;
        }
        let offset = self.offset_for_mouse(event.position);
        let Some((pressed, clicks)) = self.pressed_unit.clone() else {
            return self.select_to(offset, cx);
        };
        let unit = self.unit_at(offset, clicks);
        self.selection_reversed = unit.start < pressed.start;
        self.selected_range = pressed.start.min(unit.start)..pressed.end.max(unit.end);
        self.report_cursor(cx);
        cx.notify();
    }
}

impl TextArea {
    /// The displayed text (the placeholder when empty, atoms as chips), its
    /// styled runs and the map back to the text.
    fn display_runs(
        &self,
        window: &Window,
        placeholder_color: Hsla,
    ) -> (String, Vec<TextRun>, DisplayMap) {
        let style = window.text_style();
        let is_placeholder = self.shows_placeholder();
        let (text, map) = if is_placeholder {
            (self.placeholder.to_string(), DisplayMap::default())
        } else if self.masked {
            DisplayMap::masked(&self.content)
        } else {
            DisplayMap::build(&self.content, &self.display_atoms())
        };
        let color = if is_placeholder {
            placeholder_color
        } else {
            style.color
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
            return (text, vec![base], map);
        }
        // Highlights and the IME range never style a chip.
        let highlights: Vec<_> = self
            .highlights
            .iter()
            .flat_map(|(range, style)| {
                map.ranges_outside_atoms(range)
                    .into_iter()
                    .map(move |r| (r, *style))
            })
            .collect();
        let marked = self
            .marked_range
            .as_ref()
            .map(|r| map.to_display(r.start)..map.to_display(r.end));
        let runs = build_runs(&text, &base, &highlights, marked.as_ref());
        (text, runs, map)
    }
}

impl Layout {
    /// The position of a text offset.
    fn position_for_offset(&self, offset: usize) -> Option<Point<Pixels>> {
        self.position_for_display(self.map.to_display(offset))
    }

    fn position_for_display(&self, offset: usize) -> Option<Point<Pixels>> {
        let (start, top, line) = self
            .lines
            .iter()
            .rev()
            .find(|(start, _, _)| *start <= offset)?;
        let local = line.position_for_index(offset - start, self.line_height)?;
        Some(point(local.x, local.y + *top))
    }

    /// The text offset nearest `position`, at most `len`.
    fn offset_for_position(&self, position: Point<Pixels>, len: usize) -> usize {
        let end = self
            .lines
            .last()
            .map_or(0, |(start, _, line)| start + line.len());
        self.map
            .to_buffer(self.display_offset_for_position(position, end))
            .min(len)
    }

    fn display_offset_for_position(&self, position: Point<Pixels>, len: usize) -> usize {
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
        self.selected_range = self.snap_out(range_from_utf16(&self.content, &range_utf16));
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
        // Android's keyboard types Enter instead of pressing it.
        if self.single_line && new_text == "\n" {
            self.marked_range = None;
            return cx.emit(TextAreaEvent::Submit);
        }
        let range = range_utf16
            .as_ref()
            .map(|r| range_from_utf16(&self.content, r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.replace(range, new_text, Edit::Typing, cx);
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
        text_atoms::map_through_edit(&mut self.atoms, &range, new_text.len());
        self.map_inline_chip(&range, new_text.len());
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
        let drop_target = cx.theme().colors.drop_target;
        let menu = self.render_menu(window, cx);
        let field = div()
            .id("text-area")
            .role(if self.masked {
                Role::PasswordInput
            } else if self.single_line {
                Role::TextInput
            } else {
                Role::MultilineTextInput
            })
            .aria_label(
                self.name
                    .clone()
                    .unwrap_or_else(|| self.placeholder.clone()),
            )
            .aria_placeholder(self.placeholder.clone())
            .aria_value(SharedString::from(if self.masked {
                "•".repeat(self.content.chars().count())
            } else {
                self.content.clone()
            }))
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
            .on_action(cx.listener(Self::select_document_start))
            .on_action(cx.listener(Self::select_document_end))
            .on_action(cx.listener(Self::delete_to_line_start))
            .on_action(cx.listener(Self::delete_to_line_end))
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
            .on_action(cx.listener(Self::open_menu))
            .editing_menu(&cx.entity())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(drop_target))
            .on_drop(cx.listener(Self::on_drop_paths))
            .child(TextAreaElement { input: cx.entity() });
        div().w_full().child(field).children(menu)
    }
}

// ---- element -----------------------------------------------------------

struct TextAreaElement {
    input: Entity<TextArea>,
}

struct Prepaint {
    lines: Vec<(usize, Pixels, WrappedLine)>,
    line_height: Pixels,
    map: DisplayMap,
    chips: Vec<PaintQuad>,
    icons: Vec<ChipIcon>,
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
        let (text, runs, _) = input.display_runs(window, placeholder_color);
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
        let is_placeholder = input.shows_placeholder();
        let (text, runs, map) = input.display_runs(window, theme_colors.text.placeholder);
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
            map,
        };
        let (chips, icons) = chip_quads(&layout, &input.display_atoms(), font_size, bounds, cx);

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
            map: layout.map,
            chips,
            icons,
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
        for quad in prepaint.chips.drain(..) {
            window.paint_quad(quad);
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
        for (icon_bounds, path, color) in prepaint.icons.drain(..) {
            let _ = window.paint_svg(
                icon_bounds,
                path,
                None,
                TransformationMatrix::unit(),
                color,
                cx,
            );
        }
        if let Some(cursor) = prepaint.cursor.take() {
            window.paint_quad(cursor);
        }
        let lines = std::mem::take(&mut prepaint.lines);
        let map = std::mem::take(&mut prepaint.map);
        let line_height = prepaint.line_height;
        self.input.update(cx, |input, cx| {
            input.layout = Some(Layout {
                lines,
                line_height,
                bounds,
                map,
            });
            if std::mem::take(&mut input.reveal_pending) {
                cx.emit(TextAreaEvent::RevealCaret);
            }
        });
    }
}

/// A chip icon: bounds, asset path and colour.
type ChipIcon = (Bounds<Pixels>, SharedString, Hsla);

/// The chips' backgrounds (one per visual row a chip spans) and icons, in
/// window coordinates.
fn chip_quads(
    layout: &Layout,
    atoms: &[Atom],
    font_size: Pixels,
    bounds: Bounds<Pixels>,
    cx: &App,
) -> (Vec<PaintQuad>, Vec<ChipIcon>) {
    let colors = &cx.theme().colors;
    let line_height = layout.line_height;
    // The web chip: 1.25rem tall in a 1.45rem line, 1px from its neighbours.
    let height = (line_height - px(4.)).max(font_size);
    let inset = (line_height - height) / 2.;
    let icon_size = font_size * 0.8;
    let mut chips = Vec::new();
    let mut icons = Vec::new();
    for mapped in &layout.map.atoms {
        let Some(atom) = atoms.get(mapped.ix) else {
            continue;
        };
        let (Some(mut a), Some(b)) = (
            layout.position_for_display(mapped.display.start),
            layout.position_for_display(mapped.display.end),
        ) else {
            continue;
        };
        // A chip that starts a wrapped row reports the previous row's end.
        let first = mapped.display.start + '\u{a0}'.len_utf8();
        if let Some(next) = layout.position_for_display(first)
            && next.y > a.y
        {
            a = point(Pixels::ZERO, next.y);
        }
        let mut row = |x0: Pixels, x1: Pixels, y: Pixels| {
            chips.push(quad(
                Bounds::from_corners(
                    bounds.origin + point(x0 + px(1.), y + inset),
                    bounds.origin + point(x1 - px(1.), y + inset + height),
                ),
                px(5.),
                colors.element.background,
                px(1.),
                colors.border.default,
                Default::default(),
            ));
        };
        if a.y == b.y {
            row(a.x, b.x, a.y);
        } else {
            // A chip wider than the editor wraps: one piece per row.
            row(a.x, bounds.size.width, a.y);
            row(Pixels::ZERO, b.x, b.y);
        }
        let slot = mapped.display.start + ICON_SLOT.start..mapped.display.start + ICON_SLOT.end;
        if let (Some(s0), Some(s1)) = (
            layout.position_for_display(slot.start),
            layout.position_for_display(slot.end),
        ) && s0.y == s1.y
        {
            let x = s0.x + (s1.x - s0.x - icon_size) / 2.;
            let y = s0.y + (line_height - icon_size) / 2.;
            icons.push((
                Bounds::new(bounds.origin + point(x, y), size(icon_size, icon_size)),
                SharedString::from(atom.icon.path()),
                atom.icon_color.hsla(cx),
            ));
        }
    }
    (chips, icons)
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
/// Where an anchor at `at` ends up after `range` is replaced by `inserted`
/// bytes: before the edit it stays (also at its start), after it shifts, and
/// inside it moves to the edit's start.
fn map_anchor(at: usize, range: &Range<usize>, inserted: usize) -> usize {
    if at <= range.start {
        at
    } else if at >= range.end {
        at - range.len() + inserted
    } else {
        range.start
    }
}

/// `offset` clamped to the text and moved back to a character boundary.
fn clamp_to_boundary(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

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
#[path = "tests/text_area.rs"]
mod tests;
