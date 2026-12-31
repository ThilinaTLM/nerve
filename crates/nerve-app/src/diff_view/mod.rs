//! `DiffView`: a read-only diff of one file, fed by any source. Git Changes
//! diffs (`git.file.diff.get`) and the PR Files tab (`github.pr.file.diff.get`)
//! both hand it an original and a modified text via [`DiffState`]; the view
//! diffs them by line ([`model`]), folds unchanged stretches, and draws the
//! rows in a `list` in the code editor's look: mono font, line height, muted
//! line numbers, status tints, word-level changes ([`words`]) and the editor's unbudgeted syntax highlighter
//! (`code_syntax.rs`, parsed once per side).
//!
//! Its controls float over the rows ([`chrome`]): previous/next change,
//! Unified/Split, Find, Open file and More at the top end, mirrored in a
//! right-click menu. Long lines scroll sideways beside their line numbers, both
//! split columns together, or wrap (Wrap lines, remembered for the next diff). Text selects per row and side ([`select`]).

mod chrome;
pub mod model;
mod select;
mod words;

use std::cell::Cell;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ListAlignment, ListOffset, ListState,
    ParentElement, Pixels, Point, Render, ScrollEvent, SharedString, StatefulInteractiveElement,
    Styled, StyledText, Subscription, Task, Window, canvas, div, list, prelude::FluentBuilder, px,
    rems,
};
use nerve_ui::components::{
    EmptyState, FloatingLayer, FloatingNotice, ScrollbarExt, SideScroll, SyntaxSpans, code_runs,
    code_width,
};
use nerve_ui::icon::IconName;
use nerve_ui::phone::touch_sizes;
use nerve_ui::prelude::*;
use nerve_ui::selection::{
    Pointer, PointerHandler, PointerLayer, RowScope, Selectable, SourceMap, TextKind, TextSlot,
};
use nerve_ui::style::TextRole;
use nerve_ui::text_area::{TextArea, TextAreaEvent};

use crate::code_syntax::spans_of;
use crate::local_storage::LocalStorage;
use crate::markdown::highlight;

pub use self::model::{DiffContent, Layout};
use self::model::{DiffModel, LineKind, Row, Side, line_spans, row_at};
use self::select::SelectState;

const LAYOUT_KEY: &str = "diff.layout";
/// Whether long lines wrap in the next diff that opens.
const WRAP_KEY: &str = "diff.wrapLines";
/// How far beyond the viewport rows are laid out.
const OVERDRAW: Pixels = px(200.);
/// Space after the text of a line.
const TEXT_END: gpui::Rems = rems(0.75);
/// The code editor's line height.
const LINE_HEIGHT: gpui::Rems = rems(1.25);

/// What a source tells the view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffState {
    /// Nothing selected.
    #[allow(
        dead_code,
        reason = "for sources that can have no selection (PR Files)"
    )]
    None,
    Loading,
    Error(SharedString),
    Content(DiffInput),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffInput {
    /// Names the language (and the empty message's file).
    pub path: String,
    pub content: DiffContent,
    /// Shown when both texts are equal ("No staged changes").
    pub empty: SharedString,
}

pub enum DiffViewEvent {
    /// The Retry button of the error state.
    Retry,
    /// The Open file button: open the file at `line` (1-based, in the
    /// modified text), the change the arrows last went to.
    OpenFile { line: u32 },
}

impl EventEmitter<DiffViewEvent> for DiffView {}

enum Shown {
    None,
    Loading,
    Error(SharedString),
    Message {
        icon: IconName,
        title: SharedString,
        detail: SharedString,
    },
    Diff(Box<Loaded>),
}

struct Loaded {
    path: String,
    model: DiffModel,
    rows: Vec<Row>,
    /// Row indices where a run of changes starts.
    changes: Vec<usize>,
    /// The width of the widest line at a rem size, while lines do not wrap.
    line_width: Option<(Pixels, Pixels)>,
    number_width: usize,
    /// Syntax spans of the original and modified texts, once parsed.
    spans: [Option<SyntaxSpans>; 2],
}

/// The find panel's state.
struct Find {
    input: Entity<TextArea>,
    open: bool,
    /// Search the original side too.
    both: bool,
    /// `(line index, byte range in the line)`, in line order.
    matches: Vec<(usize, Range<usize>)>,
    current: Option<usize>,
}

/// An open menu and where its pointer pressed.
enum Menu {
    More(Point<Pixels>),
    Context(Point<Pixels>),
}

pub struct DiffView {
    id: SharedString,
    shown: Shown,
    layout: Layout,
    expanded: HashSet<usize>,
    /// The change the arrows last went to.
    cursor: Option<usize>,
    /// A refresh failed while the old diff stays up.
    refresh_error: Option<SharedString>,
    list: ListState,
    /// The rows are new to `list` and have no estimated heights yet.
    estimate: bool,
    /// The list's width at its last layout.
    list_width: Rc<Cell<Pixels>>,
    /// Long lines wrap instead of scrolling sideways.
    wrap: bool,
    side_scroll: SideScroll,
    task: Option<Task<()>>,
    highlight_task: Option<Task<()>>,
    select: SelectState,
    find: Find,
    /// The open More or context menu's position.
    menu: Option<Menu>,
    /// Whether the owner handles [`DiffViewEvent::OpenFile`].
    can_open: bool,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for DiffView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DiffView {
    pub fn new(id: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let layout = match LocalStorage::get::<String>(cx, LAYOUT_KEY).as_deref() {
            // Two columns of code have no room on a phone.
            Some("split") if !touch_sizes() => Layout::Split,
            _ => Layout::Unified,
        };
        let input = cx.new(|cx| TextArea::new(cx).single_line(true).placeholder("Find"));
        let subscription = cx.subscribe(&input, |this, _, event: &TextAreaEvent, cx| match event {
            TextAreaEvent::Changed => this.search(cx),
            TextAreaEvent::Submit => this.step_match(true, cx),
            TextAreaEvent::SubmitBackward => this.step_match(false, cx),
            _ => {}
        });
        Self {
            id: id.into(),
            shown: Shown::None,
            layout,
            expanded: HashSet::new(),
            cursor: None,
            refresh_error: None,
            list: ListState::new(0, ListAlignment::Top, OVERDRAW),
            estimate: false,
            list_width: Rc::default(),
            wrap: LocalStorage::get(cx, WRAP_KEY).unwrap_or_else(touch_sizes),
            side_scroll: SideScroll::default(),
            task: None,
            highlight_task: None,
            select: SelectState::new(),
            find: Find {
                input,
                open: false,
                both: false,
                matches: Vec::new(),
                current: None,
            },
            menu: None,
            can_open: false,
            focus: cx.focus_handle(),
            _subscriptions: vec![subscription],
        }
    }

    /// Shows the Open file button; the owner handles
    /// [`DiffViewEvent::OpenFile`].
    pub fn set_can_open_file(&mut self, can_open: bool, cx: &mut Context<Self>) {
        if self.can_open != can_open {
            self.can_open = can_open;
            cx.notify();
        }
    }

    /// Shows `state`. The same text keeps the scroll position and unfolded
    /// stretches; a different file resets them.
    pub fn set_state(&mut self, state: DiffState, cx: &mut Context<Self>) {
        self.refresh_error = None;
        match state {
            DiffState::None => self.show(Shown::None, cx),
            DiffState::Loading => self.show(Shown::Loading, cx),
            DiffState::Error(message) => self.show(Shown::Error(message), cx),
            DiffState::Content(input) => match input.content {
                DiffContent::Binary => self.show(
                    Shown::Message {
                        icon: IconName::FileCode,
                        title: "Binary diff unavailable".into(),
                        detail: "Git reports that this binary file changed.".into(),
                    },
                    cx,
                ),
                DiffContent::Unavailable(reason) => self.show(
                    Shown::Message {
                        icon: IconName::TriangleAlert,
                        title: "Diff unavailable".into(),
                        detail: reason.into(),
                    },
                    cx,
                ),
                DiffContent::Text { original, modified } => {
                    if let Shown::Diff(loaded) = &self.shown
                        && loaded.path == input.path
                        && loaded.model.original == original
                        && loaded.model.modified == modified
                    {
                        self.task = None;
                        cx.notify();
                        return;
                    }
                    let (path, empty) = (input.path, input.empty);
                    self.task = Some(cx.spawn(async move |this, cx| {
                        let model = cx
                            .background_spawn(async move { DiffModel::new(original, modified) })
                            .await;
                        let _ = this.update(cx, |this, cx| this.loaded(path, empty, model, cx));
                    }));
                }
            },
        }
    }

    /// A refresh failed; the current diff stays, with the error under it.
    pub fn set_refresh_error(&mut self, error: Option<SharedString>, cx: &mut Context<Self>) {
        self.refresh_error = error;
        cx.notify();
    }

    fn show(&mut self, shown: Shown, cx: &mut Context<Self>) {
        self.task = None;
        self.highlight_task = None;
        self.shown = shown;
        self.expanded.clear();
        self.cursor = None;
        self.select.clear();
        self.find.matches.clear();
        self.find.current = None;
        cx.notify();
    }

    fn loaded(
        &mut self,
        path: String,
        empty: SharedString,
        model: Option<DiffModel>,
        cx: &mut Context<Self>,
    ) {
        let same_file = matches!(&self.shown, Shown::Diff(l) if l.path == path);
        let shown = match model {
            None => Shown::Message {
                icon: IconName::FileCode,
                title: "Diff too large".into(),
                detail: path.clone().into(),
            },
            Some(model) if !model.has_changes() => Shown::Message {
                icon: IconName::FileCode,
                title: empty,
                detail: SharedString::default(),
            },
            Some(model) => {
                let lang = highlight::language_for_path(&path);
                let (original, modified) = (model.original.clone(), model.modified.clone());
                // A refresh keeps the reader's place, see `relayout`.
                let rows = match &mut self.shown {
                    Shown::Diff(old) if same_file => std::mem::take(&mut old.rows),
                    _ => Vec::new(),
                };
                self.shown = Shown::Diff(Box::new(Loaded {
                    path,
                    number_width: model.number_width(),
                    model,
                    rows,
                    changes: Vec::new(),
                    line_width: None,
                    spans: [None, None],
                }));
                if !same_file {
                    self.expanded.clear();
                    self.cursor = None;
                    self.side_scroll.reset();
                }
                self.select.clear();
                self.relayout();
                self.search(cx);
                self.highlight(lang, original, modified, cx);
                cx.notify();
                return;
            }
        };
        self.highlight_task = None;
        self.shown = shown;
        cx.notify();
    }

    /// Parses both texts once, in the background, then repaints with colours.
    fn highlight(
        &mut self,
        lang: Option<&'static str>,
        original: String,
        modified: String,
        cx: &mut Context<Self>,
    ) {
        let Some(lang) = lang else {
            self.highlight_task = None;
            return;
        };
        self.highlight_task = Some(cx.spawn(async move |this, cx| {
            let spans = [
                spans_of(lang, original, cx).await,
                spans_of(lang, modified, cx).await,
            ];
            let _ = this.update(cx, |this, cx| {
                if let Shown::Diff(loaded) = &mut this.shown {
                    loaded.spans = spans;
                    cx.notify();
                }
            });
        }));
    }

    fn set_layout(&mut self, layout: Layout, cx: &mut Context<Self>) {
        self.layout = layout;
        let name = if layout == Layout::Split {
            "split"
        } else {
            "unified"
        };
        LocalStorage::set(cx, LAYOUT_KEY, name);
        self.cursor = None;
        self.select.clear();
        self.relayout();
        cx.notify();
    }

    fn toggle_wrap(&mut self, cx: &mut Context<Self>) {
        self.wrap = !self.wrap;
        LocalStorage::set(cx, WRAP_KEY, &self.wrap);
        self.side_scroll.reset();
        self.list.remeasure();
        cx.notify();
    }

    /// Rebuilds the rows after the text, the layout or the unfolded set
    /// changed. The line at the top stays there.
    fn relayout(&mut self) {
        self.select.clear();
        let Shown::Diff(loaded) = &mut self.shown else {
            return;
        };
        let model = &loaded.model;
        let top = self.list.logical_scroll_top();
        let old = loaded.rows.get(top.item_ix).copied();
        loaded.rows = model.rows(self.layout, &self.expanded);
        loaded.changes = model.change_rows(&loaded.rows);
        self.list.reset(loaded.rows.len());
        self.estimate = true;
        if let Some(old) = old {
            let item_ix = row_at(&loaded.rows, old.first_line());
            let same = loaded.rows.get(item_ix) == Some(&old);
            self.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item: if same { top.offset_in_item } else { px(0.) },
            });
        }
    }

    /// Scrolls to `row` with a few rows before it, clear of the floating
    /// chrome.
    fn scroll_to_row(&self, row: usize) {
        self.list.scroll_to(ListOffset {
            item_ix: row.saturating_sub(3),
            offset_in_item: px(0.),
        });
    }

    /// Tells the side scroll how wide the lines are.
    fn measure_lines(&mut self, window: &Window) {
        let rem = window.rem_size();
        let Shown::Diff(loaded) = &mut self.shown else {
            return;
        };
        if loaded.line_width.is_some_and(|(at, _)| at == rem) {
            return;
        }
        let model = &loaded.model;
        let lines = model.lines.iter().map(|line| model.text(line));
        let width = code_width(lines, window) + TEXT_END.to_pixels(rem);
        loaded.line_width = Some((rem, width));
        self.side_scroll.set_content_width(width);
    }

    fn unfold(&mut self, from: usize, cx: &mut Context<Self>) {
        self.expanded.insert(from);
        self.relayout();
        cx.notify();
    }

    /// Expands every folded stretch, or folds them all again.
    fn toggle_expand_all(&mut self, cx: &mut Context<Self>) {
        let Shown::Diff(loaded) = &self.shown else {
            return;
        };
        if self.expanded.is_empty() {
            self.expanded = loaded
                .model
                .folds()
                .into_iter()
                .map(|(from, _)| from)
                .collect();
        } else {
            self.expanded.clear();
        }
        self.relayout();
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Shown::Diff(loaded) = &self.shown else {
            return;
        };
        let count = loaded.changes.len();
        if count == 0 {
            return;
        }
        let next = match (self.cursor, forward) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(c), true) => (c + 1) % count,
            (Some(c), false) => (c + count - 1) % count,
        };
        self.cursor = Some(next);
        self.scroll_to_row(loaded.changes[next]);
        cx.notify();
    }

    /// The line to open in the file: the modified-text line of the current
    /// change (the first one before any arrow press).
    fn open_line(&self) -> u32 {
        let Shown::Diff(loaded) = &self.shown else {
            return 1;
        };
        let row = loaded.changes.get(self.cursor.unwrap_or(0)).copied();
        let first = row.and_then(|r| match loaded.rows.get(r)? {
            Row::Line(i) => Some(*i),
            Row::Pair(l, r) => l.or(*r),
            Row::Fold { .. } => None,
        });
        let lines = &loaded.model.lines;
        first
            .and_then(|i| lines[i..].iter().find_map(|l| l.new))
            .or_else(|| lines.iter().rev().find_map(|l| l.new))
            .unwrap_or(1)
    }

    // ---------- find ----------

    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find.open = true;
        self.select.clear();
        let handle = self.find.input.read(cx).focus_handle_ref().clone();
        self.find.input.update(cx, |i, cx| i.select_all_text(cx));
        window.focus(&handle, cx);
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find.open = false;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let query = self.find.input.read(cx).text().to_ascii_lowercase();
        self.find.matches.clear();
        self.find.current = None;
        if let Shown::Diff(loaded) = &self.shown
            && !query.is_empty()
        {
            for (ix, line) in loaded.model.lines.iter().enumerate() {
                if line.side == Side::Original && !self.find.both {
                    continue;
                }
                for range in words::find_ranges(loaded.model.text(line), &query) {
                    self.find.matches.push((ix, range));
                }
            }
            if !self.find.matches.is_empty() {
                self.find.current = Some(0);
                self.reveal_match(cx);
            }
        }
        cx.notify();
    }

    fn step_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.find.matches.len();
        if count == 0 {
            return;
        }
        self.find.current = Some(match (self.find.current, forward) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(c), true) => (c + 1) % count,
            (Some(c), false) => (c + count - 1) % count,
        });
        self.reveal_match(cx);
        cx.notify();
    }

    /// Scrolls to the current match, unfolding the stretch it is in.
    fn reveal_match(&mut self, _cx: &mut Context<Self>) {
        let Some((line, _)) = self.find.current.and_then(|c| self.find.matches.get(c)) else {
            return;
        };
        let line = *line;
        let Shown::Diff(loaded) = &self.shown else {
            return;
        };
        if let Some((from, _)) = loaded
            .model
            .folds()
            .into_iter()
            .find(|(from, to)| (*from..*to).contains(&line))
            && !self.expanded.contains(&from)
        {
            self.expanded.insert(from);
            self.relayout();
        }
        let Shown::Diff(loaded) = &self.shown else {
            return;
        };
        let row = loaded.rows.iter().position(|row| match row {
            Row::Line(i) => *i == line,
            Row::Pair(l, r) => *l == Some(line) || *r == Some(line),
            Row::Fold { .. } => false,
        });
        if let Some(row) = row {
            self.scroll_to_row(row);
        }
    }

    // ---------- selection ----------

    fn pointer(&mut self, event: Pointer, cx: &mut Context<Self>) -> bool {
        let (consumed, changed) = self.select.pointer(event, self.layout == Layout::Split);
        if changed {
            cx.notify();
        }
        consumed
    }

    /// The selected text, while the view has the focus.
    pub fn focused_selection(&self, window: &Window, cx: &App) -> Option<String> {
        (self.focus.contains_focused(window, cx))
            .then(|| self.selected_text())
            .flatten()
    }

    /// The text of the selection: the lines of the selected side.
    fn selected_text(&self) -> Option<String> {
        let range = self.select.range()?;
        let Shown::Diff(loaded) = &self.shown else {
            return None;
        };
        let side = self.select.side;
        let mut rows = Vec::new();
        for ix in range.start.row..=range.end.row {
            let line = match loaded.rows.get(ix)? {
                Row::Line(i) => Some(*i),
                Row::Pair(l, r) => [l, r][side].as_ref().copied(),
                Row::Fold { .. } => None,
            };
            if let Some(line) = line {
                rows.push((ix, loaded.model.text(&loaded.model.lines[line])));
            }
        }
        let text = select::assemble(&rows, &range);
        (!text.is_empty()).then_some(text)
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let m = &key.modifiers;
        if key.key == "escape" && !m.modified() && self.menu.take().is_some() {
            cx.notify();
            cx.stop_propagation();
            return;
        }
        let command = (m.platform || m.control) && !m.alt && !m.shift;
        if command && key.key == "c" {
            if let Some(text) = self.selected_text() {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                cx.stop_propagation();
            }
        } else if command && key.key == "f" {
            self.open_find(window, cx);
            cx.stop_propagation();
        } else if key.key == "escape" && !m.modified() {
            if self.select.clear() {
                cx.notify();
            } else if self.find.open {
                self.close_find(window, cx);
            }
        }
    }

    // ---------- rendering ----------

    /// The code of one line: syntax colours, word-level changes, find
    /// matches; joined to the selection of `host` when given.
    fn text_of(
        &self,
        loaded: &Loaded,
        ix: usize,
        selectable: Option<(usize, usize)>,
        cx: &App,
    ) -> AnyElement {
        let c = &cx.theme().colors;
        let line = &loaded.model.lines[ix];
        let text = loaded.model.text(line);
        if text.is_empty() {
            return div().into_any_element();
        }
        let spans = match line.side {
            Side::Original => &loaded.spans[0],
            Side::Modified => &loaded.spans[1],
        };
        let own = spans
            .as_ref()
            .map(|all| line_spans(all, &line.range))
            .unwrap_or_default();
        let mut runs = code_runs(text, &own, cx);
        if let Some(ranges) = loaded.model.words.get(&ix) {
            let tint = match line.kind {
                LineKind::Added => c.success.fg.opacity(0.3),
                _ => c.destructive.fg.opacity(0.3),
            };
            runs = words::with_background(runs, ranges, tint);
        }
        let first = self.find.matches.partition_point(|(l, _)| *l < ix);
        let found: Vec<(Range<usize>, bool)> = self.find.matches[first..]
            .iter()
            .enumerate()
            .take_while(|(_, (l, _))| *l == ix)
            .map(|(k, (_, r))| (r.clone(), self.find.current == Some(first + k)))
            .collect();
        for (range, current) in found {
            let tint = c.warning.fg.opacity(if current { 0.7 } else { 0.35 });
            runs = words::with_background(runs, &[range], tint);
        }
        let styled = StyledText::new(SharedString::from(text.to_string())).with_runs(runs);
        match selectable {
            Some((side, row)) => {
                let layout = styled.layout().clone();
                Selectable::new(
                    styled.into_any_element(),
                    layout,
                    TextSlot {
                        scope: RowScope {
                            host: self.select.hosts[side].clone(),
                            row,
                        },
                        slot: 0,
                        tight: false,
                    },
                    TextKind::Code,
                    text.to_string(),
                    SourceMap::identity(text.len(), 0),
                )
                .into_any_element()
            }
            None => styled.into_any_element(),
        }
    }

    /// The text column of a row: wrapped, or at the shared sideways offset.
    fn text_column(&self, text: AnyElement) -> Div {
        let text = div().pr(TEXT_END).child(text);
        if self.wrap {
            div().flex_1().min_w_0().child(text)
        } else {
            self.side_scroll.clip(text)
        }
    }

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Shown::Diff(loaded) = &self.shown else {
            return div().into_any_element();
        };
        let Some(row) = loaded.rows.get(ix) else {
            return div().into_any_element();
        };
        let c = cx.theme().colors.clone();
        let digits = loaded.number_width;
        let cursor_row = self.cursor.and_then(|i| loaded.changes.get(i)).copied();
        let number = |n: Option<u32>| {
            div()
                .flex_none()
                .w(rems(0.6 * digits as f32 + 0.75))
                .px_1()
                .text_right()
                .text_color(c.text.muted)
                .children(n.map(|n| n.to_string()))
        };
        let tint = |kind: LineKind| match kind {
            LineKind::Added => Some(c.success.background),
            LineKind::Removed => Some(c.destructive.background),
            LineKind::Context => None,
        };
        let marker = |kind: LineKind| match kind {
            LineKind::Added => ("+", c.success.fg),
            LineKind::Removed => ("\u{2212}", c.destructive.fg),
            LineKind::Context => (" ", c.text.muted),
        };
        let base = div()
            .id(SharedString::from(format!("{}-row-{ix}", self.id)))
            .flex()
            .w_full()
            .min_h(LINE_HEIGHT)
            .when(cursor_row == Some(ix), |d| d.bg(c.ghost.hover));
        let row = match *row {
            Row::Fold { from, to } => base
                .items_center()
                .px_3()
                .bg(c.surface.well)
                .text_color(c.text.muted)
                .font_family(nerve_ui::style::FONT_SANS)
                .cursor_pointer()
                .hover(|s| s.bg(c.element.hover))
                .on_click(cx.listener(move |this, _, _, cx| this.unfold(from, cx)))
                .child(format!("{} unchanged lines", to - from)),
            Row::Line(i) => {
                let line = &loaded.model.lines[i];
                let (mark, mark_color) = marker(line.kind);
                base.when_some(tint(line.kind), |d, bg| d.bg(bg))
                    .child(number(line.old))
                    .child(number(line.new))
                    .child(
                        div()
                            .flex_none()
                            .w(rems(1.))
                            .text_color(mark_color)
                            .child(mark),
                    )
                    .child(self.text_column(self.text_of(loaded, i, Some((0, ix)), cx)))
            }
            Row::Pair(l, r) => {
                // As high as the row, whose lines may wrap differently.
                let half = |side: Option<usize>, left: bool| {
                    let el = div().flex().flex_1().min_w_0().overflow_hidden();
                    let el = if left {
                        el.border_r_1().border_color(c.border.default)
                    } else {
                        el
                    };
                    match side {
                        None => el.bg(c.surface.well),
                        Some(i) => {
                            let line = &loaded.model.lines[i];
                            let at = Some((usize::from(!left), ix));
                            el.when_some(tint(line.kind), |d, bg| d.bg(bg))
                                .child(number(if left { line.old } else { line.new }))
                                .child(self.text_column(self.text_of(loaded, i, at, cx)))
                        }
                    }
                };
                base.child(half(l, true)).child(half(r, false))
            }
        };
        div()
            .w_full()
            // Here, because `list` does not pass its text style on.
            .text_role(TextRole::Code)
            .font_mono()
            .line_height(LINE_HEIGHT)
            // Clear of the floating chrome, and of the sideways scrollbar.
            .when(ix == 0, |el| el.pt(rems(3.)))
            .when(ix + 1 == loaded.rows.len(), |el| el.pb_2())
            .child(row)
            .into_any_element()
    }
}

impl Render for DiffView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let row_height = LINE_HEIGHT.to_pixels(window.rem_size());
        if std::mem::take(&mut self.estimate) {
            let _ = self.list.clone().with_uniform_item_height(row_height);
        }
        if !self.wrap {
            self.measure_lines(window);
        }
        let c = cx.theme().colors.clone();
        let root = div()
            .id(self.id.clone())
            .relative()
            .size_full()
            .min_h_0()
            .bg(c.surface.editor)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event, window, cx| this.key_down(event, window, cx)))
            .when(self.find.open, |el| {
                el.on_action(
                    cx.listener(|this, _: &nerve_ui::text_area::Escape, window, cx| {
                        this.close_find(window, cx)
                    }),
                )
            });
        let message = |icon: IconName, title: SharedString, detail: SharedString| {
            EmptyState::new(title, detail).icon(icon).into_any_element()
        };
        let mut layer = FloatingLayer::new();
        let body: AnyElement = match &self.shown {
            Shown::None => message(IconName::FileCode, "No diff selected".into(), "".into()),
            Shown::Loading => message(IconName::LoaderCircle, "Loading diff".into(), "".into()),
            Shown::Error(error) => EmptyState::new("Could not load diff", error.clone())
                .icon(IconName::TriangleAlert)
                .action(
                    nerve_ui::components::Button::new("diff-retry", "Retry")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DiffViewEvent::Retry))),
                )
                .into_any_element(),
            Shown::Message {
                icon,
                title,
                detail,
            } => message(*icon, title.clone(), detail.clone()),
            Shown::Diff(loaded) => {
                layer = self.chrome(loaded, layer, cx);
                self.select.sync_hosts();
                let rows = list(
                    self.list.clone(),
                    cx.processor(|this, ix: usize, _, cx| this.row(ix, cx)),
                )
                .size_full();
                let handler: PointerHandler = {
                    let view = cx.entity().downgrade();
                    Rc::new(move |event, _, cx| {
                        view.update(cx, |this, cx| this.pointer(event, cx))
                            .unwrap_or(false)
                    })
                };
                let (bounds, second) = (self.select.bounds.clone(), self.select.hosts[1].clone());
                let (state, list_width) = (self.list.clone(), self.list_width.clone());
                let rows = div()
                    .size_full()
                    // A new width drops the heights of the rows out of view.
                    // The scrollbar needs an estimate until they are drawn.
                    .on_children_prepainted(move |_, _, _| {
                        let width = state.viewport_bounds().size.width;
                        if list_width.replace(width) != width {
                            let _ = state.clone().with_uniform_item_height(row_height);
                        }
                    })
                    .child(
                        canvas(
                            move |b, _, _| bounds.set(b),
                            move |_, _, _, _| second.begin_frame(),
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(rows);
                div()
                    .id(SharedString::from(format!("{}-body", self.id)))
                    .relative()
                    .size_full()
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
                    )
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                        if !this.wrap && this.side_scroll.wheel(event, window) {
                            cx.notify();
                        }
                    }))
                    .child(PointerLayer::new(rows, handler).host(self.select.hosts[0].clone()))
                    .vertical_scrollbar(
                        SharedString::from(format!("{}-scrollbar", self.id)),
                        &self.list,
                    )
                    .when(!self.wrap, |el| {
                        el.horizontal_scrollbar(
                            SharedString::from(format!("{}-side-scrollbar", self.id)),
                            &self.side_scroll,
                        )
                    })
                    .into_any_element()
            }
        };
        if let Some(error) = self.refresh_error.clone() {
            layer = layer.bottom_start(
                FloatingNotice::new("diff-refresh-error", format!("Refresh failed: {error}"))
                    .warning(),
            );
        }
        root.child(
            div()
                .size_full()
                .flex()
                .flex_col()
                .on_menu_gesture(cx.listener(|this, at: &Point<Pixels>, _, cx| {
                    this.menu = Some(Menu::Context(*at));
                    cx.notify();
                }))
                .child(body),
        )
        .child(layer)
        .children(self.menu_overlay(cx))
    }
}
