//! `DiffView`: a read-only diff of one file, fed by any source. Git Changes
//! diffs (`git.file.diff.get`) and the PR Files tab (`github.pr.file.diff.get`)
//! both hand it an original and a modified text via [`DiffState`]; the view
//! diffs them by line ([`model`]), folds unchanged stretches, and draws the
//! rows in a fixed-height `uniform_list` in the code editor's look: mono
//! font, line height, muted line numbers, status tints, word-level changes
//! ([`words`]) and the editor's unbudgeted syntax highlighter
//! (`code_syntax.rs`, parsed once per side).
//!
//! Its controls float over the rows ([`chrome`]): previous/next change,
//! Unified/Split, Find, Open file and More at the top end, mirrored in a
//! right-click menu. Text selects per row and side ([`select`]).

mod chrome;
pub mod model;
mod select;
mod words;

use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement,
    Pixels, Point, Render, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled,
    StyledText, Subscription, Task, UniformListScrollHandle, Window, canvas, div,
    prelude::FluentBuilder, rems, uniform_list,
};
use nerve_ui::components::{
    EmptyState, FloatingLayer, FloatingNotice, ScrollbarExt, SyntaxSpans, code_runs,
};
use nerve_ui::icon::IconName;
use nerve_ui::prelude::*;
use nerve_ui::selection::{
    Pointer, PointerHandler, PointerLayer, RowScope, Selectable, SourceMap, TextKind, TextSlot,
};
use nerve_ui::style::TextRole;
use nerve_ui::text_area::{TextArea, TextAreaEvent};

use crate::code_syntax::TreeSitterSyntax;
use crate::local_storage::LocalStorage;
use crate::markdown::highlight;

pub use self::model::{DiffContent, Layout};
use self::model::{DiffModel, LineKind, Row, Side, line_spans};
use self::select::SelectState;

const LAYOUT_KEY: &str = "diff.layout";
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
    /// The row with the longest text, to size the unified width.
    widest: usize,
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
    scroll: UniformListScrollHandle,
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
            Some("split") => Layout::Split,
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
            scroll: UniformListScrollHandle::new(),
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
                self.shown = Shown::Diff(Box::new(Loaded {
                    path,
                    number_width: model.number_width(),
                    model,
                    rows: Vec::new(),
                    changes: Vec::new(),
                    widest: 0,
                    spans: [None, None],
                }));
                if !same_file {
                    self.expanded.clear();
                    self.cursor = None;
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

    /// Parses both texts once, off the UI thread, then repaints with colours.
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
            let executor = cx.background_executor().clone();
            let spans = cx
                .background_spawn(async move {
                    let parse = async |text: String| spans_of(lang, &text, &executor).await;
                    [parse(original).await, parse(modified).await]
                })
                .await;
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

    /// Rebuilds the rows after the layout or the unfolded set changed.
    fn relayout(&mut self) {
        self.select.clear();
        let Shown::Diff(loaded) = &mut self.shown else {
            return;
        };
        let model = &loaded.model;
        loaded.rows = model.rows(self.layout, &self.expanded);
        loaded.changes = model.change_rows(&loaded.rows);
        let len = |ix: &Option<usize>| ix.map_or(0, |i| model.lines[i].range.len());
        loaded.widest = loaded
            .rows
            .iter()
            .enumerate()
            .max_by_key(|(_, row)| match row {
                Row::Line(i) => len(&Some(*i)),
                Row::Pair(l, r) => len(l).max(len(r)),
                Row::Fold { .. } => 0,
            })
            .map_or(0, |(ix, _)| ix);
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
        self.scroll
            .scroll_to_item(loaded.changes[next].saturating_sub(2), ScrollStrategy::Top);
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
            self.scroll
                .scroll_to_item(row.saturating_sub(3), ScrollStrategy::Top);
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

    fn rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Shown::Diff(loaded) = &self.shown else {
            return Vec::new();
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
        range
            .map(|ix| {
                let base = h_flex()
                    .id(SharedString::from(format!("{}-row-{ix}", self.id)))
                    .h(LINE_HEIGHT)
                    .min_w_full()
                    .items_center()
                    .when(cursor_row == Some(ix), |d| d.bg(c.ghost.hover));
                match loaded.rows[ix] {
                    Row::Fold { from, to } => base
                        .w_full()
                        .px_3()
                        .bg(c.surface.well)
                        .text_color(c.text.muted)
                        .font_family(nerve_ui::style::FONT_SANS)
                        .cursor_pointer()
                        .hover(|s| s.bg(c.element.hover))
                        .on_click(cx.listener(move |this, _, _, cx| this.unfold(from, cx)))
                        .child(format!("{} unchanged lines", to - from))
                        .into_any_element(),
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
                            .child(div().whitespace_nowrap().pr_3().child(self.text_of(
                                loaded,
                                i,
                                Some((0, ix)),
                                cx,
                            )))
                            .into_any_element()
                    }
                    Row::Pair(l, r) => {
                        let half = |side: Option<usize>, left: bool| {
                            let el = h_flex().flex_1().min_w_0().h_full().overflow_hidden();
                            let el = if left {
                                el.border_r_1().border_color(c.border.default)
                            } else {
                                el
                            };
                            match side {
                                None => el.bg(c.surface.well),
                                Some(i) => {
                                    let line = &loaded.model.lines[i];
                                    el.when_some(tint(line.kind), |d, bg| d.bg(bg))
                                        .child(number(if left { line.old } else { line.new }))
                                        .child(div().whitespace_nowrap().pr_2().child(
                                            self.text_of(
                                                loaded,
                                                i,
                                                Some((usize::from(!left), ix)),
                                                cx,
                                            ),
                                        ))
                                }
                            }
                        };
                        base.w_full()
                            .child(half(l, true))
                            .child(half(r, false))
                            .into_any_element()
                    }
                }
            })
            .collect()
    }
}

/// The syntax spans of `text`, waiting for a background parse to finish.
async fn spans_of(
    lang: &str,
    text: &str,
    executor: &gpui::BackgroundExecutor,
) -> Option<SyntaxSpans> {
    use nerve_ui::code_editor::{CodeSyntax, Rope};
    let mut syntax = TreeSitterSyntax::new(lang)?;
    let rope = Rope::from(text);
    syntax.reset(&rope);
    let busy = syntax.busy();
    while busy.load(std::sync::atomic::Ordering::Acquire) {
        executor.timer(std::time::Duration::from_millis(10)).await;
    }
    Some(syntax.runs(0..text.len()).into())
}

impl Render for DiffView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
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
                let mut list = uniform_list(
                    SharedString::from(format!("{}-rows", self.id)),
                    loaded.rows.len(),
                    cx.processor(|this, range, _, cx| this.rows(range, cx)),
                )
                .track_scroll(&self.scroll)
                .size_full()
                .text_role(TextRole::Code)
                .font_mono()
                .line_height(LINE_HEIGHT)
                // Clear of the floating chrome.
                .pt(rems(3.));
                if self.layout == Layout::Unified {
                    list = list
                        .with_horizontal_sizing_behavior(
                            gpui::ListHorizontalSizingBehavior::Unconstrained,
                        )
                        .with_width_from_item(Some(loaded.widest));
                }
                let handler: PointerHandler = {
                    let view = cx.entity().downgrade();
                    Rc::new(move |event, _, cx| {
                        view.update(cx, |this, cx| this.pointer(event, cx))
                            .unwrap_or(false)
                    })
                };
                let (bounds, second) = (self.select.bounds.clone(), self.select.hosts[1].clone());
                let rows = div()
                    .size_full()
                    .child(
                        canvas(
                            move |b, _, _| bounds.set(b),
                            move |_, _, _, _| second.begin_frame(),
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(list);
                div()
                    .id(SharedString::from(format!("{}-body", self.id)))
                    .relative()
                    .size_full()
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
                    )
                    .child(PointerLayer::new(rows, handler).host(self.select.hosts[0].clone()))
                    .vertical_scrollbar(
                        SharedString::from(format!("{}-scrollbar", self.id)),
                        &self.scroll,
                    )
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
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        this.menu = Some(Menu::Context(event.position));
                        cx.notify();
                    }),
                )
                .child(body),
        )
        .child(layer)
        .children(self.menu_overlay(cx))
    }
}
