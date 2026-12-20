//! `DiffView`: a read-only diff of one file, fed by any source. Git Changes
//! diffs (`git.file.diff.get`) and the PR Files tab (`github.pr.file.diff.get`)
//! both hand it an original and a modified text via [`DiffState`]; the view
//! diffs them by line ([`model`]), folds unchanged stretches, and draws the
//! rows in a fixed-height `uniform_list` with line-number gutters, status
//! tinted rows and syntax colours inside the highlight budget.
//!
//! Like the web's `CodeDiffView`: previous/next change, unified or split
//! layout (remembered), folded unchanged lines that expand on click.

pub mod model;

use std::collections::HashSet;

use gpui::{
    AnyElement, App, AppContext as _, Context, EventEmitter, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled,
    StyledText, Task, TextRun, UniformListScrollHandle, Window, div, prelude::FluentBuilder, rems,
    uniform_list,
};
use nerve_ui::components::{
    EmptyState, IconButton, ScrollbarExt, SegmentOption, SegmentedControl, SyntaxSpans, code_runs,
};
use nerve_ui::icon::IconName;
use nerve_ui::label::{Label, TextColor};
use nerve_ui::prelude::*;
use nerve_ui::style::{FONT_MONO, TextRole};
use nerve_ui::theme::Tone;

use crate::local_storage::LocalStorage;
use crate::markdown::highlight;

pub use self::model::{DiffContent, Layout};
use self::model::{DiffModel, LineKind, Row, Side, line_spans};

const LAYOUT_KEY: &str = "diff.layout";
const LINE_HEIGHT: gpui::Rems = TextRole::Code.line_height();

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
    lang: Option<&'static str>,
    model: DiffModel,
    rows: Vec<Row>,
    /// Row indices where a run of changes starts.
    changes: Vec<usize>,
    /// The row with the longest text, to size the unified width.
    widest: usize,
    number_width: usize,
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
}

impl DiffView {
    pub fn new(id: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let layout = match LocalStorage::get::<String>(cx, LAYOUT_KEY).as_deref() {
            Some("split") => Layout::Split,
            _ => Layout::Unified,
        };
        Self {
            id: id.into(),
            shown: Shown::None,
            layout,
            expanded: HashSet::new(),
            cursor: None,
            refresh_error: None,
            scroll: UniformListScrollHandle::new(),
            task: None,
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
        self.shown = shown;
        self.expanded.clear();
        self.cursor = None;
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
                self.shown = Shown::Diff(Box::new(Loaded {
                    path,
                    lang,
                    number_width: model.number_width(),
                    model,
                    rows: Vec::new(),
                    changes: Vec::new(),
                    widest: 0,
                }));
                if !same_file {
                    self.expanded.clear();
                    self.cursor = None;
                }
                self.relayout();
                cx.notify();
                return;
            }
        };
        self.shown = shown;
        cx.notify();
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
        self.relayout();
        cx.notify();
    }

    /// Rebuilds the rows after the layout or the unfolded set changed.
    fn relayout(&mut self) {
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

    // ---------- rendering ----------

    fn toolbar(&self, loaded: &Loaded, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let none = loaded.changes.is_empty();
        let layout = if self.layout == Layout::Split {
            "split"
        } else {
            "unified"
        };
        h_flex()
            .flex_none()
            .h(rems(2.))
            .px_3()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(c.border.default)
            .child(
                Label::new(SharedString::from(loaded.path.clone()))
                    .color(TextColor::Muted)
                    .truncate(),
            )
            .child(div().flex_1())
            .child(
                h_flex()
                    .gap_1()
                    .flex_none()
                    .child(
                        Label::new(format!("+{}", loaded.model.additions))
                            .color(TextColor::Status(Tone::Success)),
                    )
                    .child(
                        Label::new(format!("\u{2212}{}", loaded.model.deletions))
                            .color(TextColor::Status(Tone::Destructive)),
                    ),
            )
            .child(
                IconButton::new(
                    SharedString::from(format!("{}-prev", self.id)),
                    IconName::ChevronUp,
                    "Previous change",
                )
                .disabled(none)
                .on_click(cx.listener(|this, _, _, cx| this.step(false, cx))),
            )
            .child(
                IconButton::new(
                    SharedString::from(format!("{}-next", self.id)),
                    IconName::ChevronDown,
                    "Next change",
                )
                .disabled(none)
                .on_click(cx.listener(|this, _, _, cx| this.step(true, cx))),
            )
            .child({
                let view = cx.entity();
                SegmentedControl::new(
                    SharedString::from(format!("{}-layout", self.id)),
                    "Diff layout",
                )
                .options([
                    SegmentOption::new("unified", "Unified"),
                    SegmentOption::new("split", "Split"),
                ])
                .selected(Some(layout))
                .on_select(move |id, _, cx| {
                    let layout = if id.as_ref() == "split" {
                        Layout::Split
                    } else {
                        Layout::Unified
                    };
                    view.update(cx, |this, cx| this.set_layout(layout, cx));
                })
            })
    }

    /// The highlighted spans of each text; `None` while computing or over
    /// the highlight budget.
    fn spans(&self, loaded: &Loaded, cx: &App) -> (Option<SyntaxSpans>, Option<SyntaxSpans>) {
        let Some(lang) = loaded.lang else {
            return (None, None);
        };
        (
            highlight::highlighted(&loaded.model.original, lang, cx),
            highlight::highlighted(&loaded.model.modified, lang, cx),
        )
    }

    fn rows(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Shown::Diff(loaded) = &self.shown else {
            return Vec::new();
        };
        let spans = self.spans(loaded, cx);
        let c = cx.theme().colors.clone();
        let plain = c.syntax.plain;
        let digits = loaded.number_width;
        let cursor_row = self.cursor.and_then(|i| loaded.changes.get(i)).copied();
        let text_of = |ix: usize, cx: &App| -> AnyElement {
            let line = &loaded.model.lines[ix];
            let text = loaded.model.text(line);
            if text.is_empty() {
                return div().into_any_element();
            }
            let side_spans = match line.side {
                Side::Original => &spans.0,
                Side::Modified => &spans.1,
            };
            let runs: Vec<TextRun> = match side_spans {
                Some(all) => code_runs(text, &line_spans(all, &line.range), cx),
                None => vec![TextRun {
                    len: text.len(),
                    font: gpui::Font {
                        family: FONT_MONO.into(),
                        ..Default::default()
                    },
                    color: plain,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                }],
            };
            StyledText::new(SharedString::from(text.to_string()))
                .with_runs(runs)
                .into_any_element()
        };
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
                    .items_center();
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
                            .when(cursor_row == Some(ix), |d| {
                                d.border_l_2().border_color(c.text.accent)
                            })
                            .child(number(line.old))
                            .child(number(line.new))
                            .child(
                                div()
                                    .flex_none()
                                    .w(rems(1.))
                                    .text_color(mark_color)
                                    .child(mark),
                            )
                            .child(div().whitespace_nowrap().pr_3().child(text_of(i, cx)))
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
                                        .child(
                                            div().whitespace_nowrap().pr_2().child(text_of(i, cx)),
                                        )
                                }
                            }
                        };
                        base.w_full()
                            .when(cursor_row == Some(ix), |d| {
                                d.border_l_2().border_color(c.text.accent)
                            })
                            .child(half(l, true))
                            .child(half(r, false))
                            .into_any_element()
                    }
                }
            })
            .collect()
    }
}

impl Render for DiffView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let root = v_flex().size_full().min_h_0().bg(c.surface.editor);
        let message = |icon: IconName, title: SharedString, detail: SharedString| {
            EmptyState::new(title, detail).icon(icon).into_any_element()
        };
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
                let mut list = uniform_list(
                    SharedString::from(format!("{}-rows", self.id)),
                    loaded.rows.len(),
                    cx.processor(|this, range, _, cx| this.rows(range, cx)),
                )
                .track_scroll(&self.scroll)
                .size_full()
                .text_role(TextRole::Code)
                .font_mono();
                if self.layout == Layout::Unified {
                    list = list
                        .with_horizontal_sizing_behavior(
                            gpui::ListHorizontalSizingBehavior::Unconstrained,
                        )
                        .with_width_from_item(Some(loaded.widest));
                }
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.toolbar(loaded, cx))
                    .child(
                        div()
                            .id(SharedString::from(format!("{}-body", self.id)))
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(list)
                            .vertical_scrollbar(
                                SharedString::from(format!("{}-scrollbar", self.id)),
                                &self.scroll,
                            ),
                    )
                    .into_any_element()
            }
        };
        root.child(div().flex_1().min_h_0().flex().flex_col().child(body))
            .when_some(self.refresh_error.clone(), |d, error| {
                d.child(
                    div()
                        .flex_none()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(c.border.default)
                        .text_color(c.destructive.fg)
                        .child(format!("Refresh failed: {error}")),
                )
            })
    }
}
