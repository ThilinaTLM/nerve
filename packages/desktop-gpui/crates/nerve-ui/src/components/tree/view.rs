//! `TreeView`: the GPUI view over a [`TreeModel`]. A `uniform_list` of fixed
//! height rows, the keyboard and pointer interaction, drag and drop, the
//! inline edit row, and a decoration layer (indent guides, sticky ancestors).
//!
//! The consumer owns the data and the meaning of rows: it fills the model
//! ([`TreeView::update_model`]), draws each row's content
//! (`render_row`) and reacts to [`TreeEvent`]s. The tree draws the indent,
//! the disclosure, and the selection, focus and drop surfaces. It draws no
//! scrollbar: the container owns it (`panel_scroll_body`, fed
//! [`TreeView::scroll_handle`]).
//!
//! `render_row` runs while the tree is being rendered, so it must not read
//! the tree's own entity; give it the data it needs.

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Bounds, ClickEvent, Context, DragMoveEvent, ElementId, Entity,
    EventEmitter, ExternalPaths, FocusHandle, Focusable, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Rems, Render, Role,
    ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, Subscription, Task,
    UniformListScrollHandle, Window, div, point, px, rems, size, uniform_list,
};

use super::actions::*;
use super::decoration::{DecorationElement, Frame, GuideStyle, TreeDecoration, guide_lines};
use super::drag::{DragPreview, DraggedTreeItems, DropEffect, DropTarget};
use super::edit::RowEdit;
use super::guides;
use super::model::{
    EditTarget, Move, NodeKind, Placeholder, RowKind, TreeKey, TreeModel, TreeRow, stem_len,
};
use super::reorder::{ReorderConfig, ReorderKey, ReorderZone, zone_from_ratio};
use crate::components::scrollbar::ScrollableHandle;
use crate::icon::{Icon, IconName, Spinner};
use crate::label::{Label, TextColor};
use crate::style::{IconSize, ROW_HEIGHT, StyledExt, TextRole, h_flex, radius};
use crate::text_area::{NavKey, TextArea, TextAreaEvent};
use crate::theme::{ActiveTheme, Tone};

/// Indent per level, and the width of the disclosure column.
const INDENT: Rems = rems(1.0);
const PAD: Rems = rems(0.375);
/// Hovering a closed branch this long during a drag opens it.
pub const HOVER_EXPAND: Duration = Duration::from_millis(500);
const DRAG_TICK: Duration = Duration::from_millis(16);
/// Auto-scroll starts within this many rows of the top or bottom edge.
const EDGE_ROWS: f32 = 1.5;
/// Auto-scroll speed at the very edge.
const MAX_SCROLL_STEP: f32 = 14.0;
const MAX_STICKY: usize = 6;
/// A load that finishes within this time shows no spinner.
pub const LOADING_DELAY: Duration = Duration::from_millis(150);

/// What the tree knows about a row, for the consumer's `render_row`.
#[derive(Clone)]
pub struct RowState {
    /// The cursor is on this row.
    pub selected: bool,
    /// The row is in the marked set.
    pub marked: bool,
    /// The tree has keyboard focus.
    pub focused: bool,
    /// A drag would drop on this row.
    pub drop_target: bool,
    /// The consumer's `dimmed` predicate holds (cut or ignored entries). The
    /// tree already fades the content.
    pub dimmed: bool,
    /// An inline edit is open on this row.
    pub editing: bool,
    /// Draw this where the name goes while `editing`.
    pub edit: Option<RowEdit>,
    /// The row is drawn as a pinned ancestor.
    pub sticky: bool,
    /// The folder was asked to open and its children are still loading, and
    /// that has taken longer than [`LOADING_DELAY`]. Draw a spinner in the
    /// icon slot, at the icon's size. The row stays closed until they arrive.
    pub loading: bool,
}

#[derive(Clone, Debug)]
pub enum TreeEvent<K> {
    /// A leaf was clicked or opened with Enter.
    Activate(K),
    /// A leaf was double-clicked or opened with Mod+Enter.
    Secondary(K),
    /// A context menu was asked for: right click (`target` is the row under
    /// the pointer, `None` on empty space) or the keyboard. `selection` is
    /// what the menu acts on.
    ContextMenu {
        target: Option<K>,
        selection: Vec<K>,
        position: Point<Pixels>,
    },
    /// A branch was expanded and does not have its children.
    LoadChildren(K),
    /// The retry of a failed load (`None`: the roots).
    Retry(Option<K>),
    SelectionChanged,
    /// Branches were expanded or collapsed (by the user, or by the model's
    /// own navigation). Read [`TreeModel::expanded`] for the new set.
    ExpansionChanged,
    EditCommitted {
        target: EditTarget<K>,
        text: String,
    },
    EditCancelled(EditTarget<K>),
    /// Rows were dropped.
    Drop {
        target: DropTarget<K>,
        items: Vec<K>,
        effect: DropEffect,
    },
    /// Rows were reordered (see [`TreeView::reorder`]): `sources` go
    /// `zone` of `target` (`None`: the top level, with `Inside`). The tree
    /// changes nothing; apply the move to your data.
    Reorder {
        sources: Vec<K>,
        target: Option<K>,
        zone: ReorderZone,
    },
    /// Files from the OS were dropped.
    DropExternal {
        target: DropTarget<K>,
        paths: Vec<PathBuf>,
    },
}

type RenderRow<K> = Rc<dyn Fn(&TreeRow<K>, RowState, &mut Window, &mut App) -> AnyElement>;
type CanDrop<K> = Rc<dyn Fn(&DropTarget<K>, &DraggedTreeItems<K>) -> DropEffect>;
type CanDropExternal<K> = Rc<dyn Fn(&DropTarget<K>, &[PathBuf]) -> DropEffect>;
type Validate<K> = Rc<dyn Fn(&EditTarget<K>, &str) -> Option<SharedString>>;
type Disclosure<K> = Rc<dyn Fn(&TreeRow<K>) -> bool>;
type Dimmed<K> = Rc<dyn Fn(&K) -> bool>;
type EmptyLabel<K> = Rc<dyn Fn(Option<&K>) -> SharedString>;

/// What dropping rows does in this tree. Exclusive per instance.
enum DropMode<K> {
    /// Drop onto a target row (files, sections): the consumer answers what
    /// each target does. The default; nothing drops until `can_drop` is set.
    Onto {
        can_drop: Option<CanDrop<K>>,
        can_drop_external: Option<CanDropExternal<K>>,
    },
    /// Drop between rows or inside containers, and move with Alt+arrows.
    Reorder(ReorderConfig<K>),
}

/// The placement the pointer would drop on, valid ones only.
struct ReorderHover<K> {
    target: Option<K>,
    zone: ReorderZone,
    /// The collapsed container the pointer is inside, and since when.
    closed_branch: Option<(K, Instant)>,
}

struct DropHover<K> {
    target: DropTarget<K>,
    effect: DropEffect,
    /// The closed branch the pointer is over, and since when.
    closed_branch: Option<(K, Instant)>,
}

struct EditSession<K> {
    target: EditTarget<K>,
    field: Entity<TextArea>,
    error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

enum Reveal<K> {
    Key(K),
    /// The create row under this parent.
    Create(Option<K>),
}

pub struct TreeView<K: TreeKey> {
    id: ElementId,
    model: TreeModel<K>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    render_row: RenderRow<K>,
    drop_mode: DropMode<K>,
    validate: Option<Validate<K>>,
    dimmed: Option<Dimmed<K>>,
    empty_label: Option<EmptyLabel<K>>,
    row_height: Rems,
    disclosure: Disclosure<K>,
    bottom_padding: Rems,
    guides: bool,
    sticky: bool,
    sticky_background: Option<Hsla>,
    epoch: Instant,
    seen_selection: u64,
    /// An order-independent digest of the expanded set at the last `sync`.
    seen_expansion: u64,
    reveal: Option<Reveal<K>>,
    selection_cache: Option<(u64, u64, Rc<Vec<K>>)>,
    drop_hover: Option<DropHover<K>>,
    reorder_hover: Option<ReorderHover<K>>,
    edge_velocity: f32,
    drag_ticking: bool,
    _drag_task: Option<Task<()>>,
    edit: Option<EditSession<K>>,
    /// Rows waiting for children, and since when.
    loading: HashMap<K, Instant>,
    _loading_task: Option<Task<()>>,
}

impl<K: TreeKey> EventEmitter<TreeEvent<K>> for TreeView<K> {}

impl<K: TreeKey> Focusable for TreeView<K> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl<K: TreeKey> TreeView<K> {
    /// `render_row` draws a row's content: icon, name and decorations. The
    /// tree adds the indent and disclosure in front of it.
    pub fn new(
        id: impl Into<ElementId>,
        render_row: impl Fn(&TreeRow<K>, RowState, &mut Window, &mut App) -> AnyElement + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id: id.into(),
            model: TreeModel::new(),
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            render_row: Rc::new(render_row),
            drop_mode: DropMode::Onto {
                can_drop: None,
                can_drop_external: None,
            },
            validate: None,
            dimmed: None,
            empty_label: None,
            row_height: ROW_HEIGHT,
            disclosure: Rc::new(|_| true),
            bottom_padding: rems(0.),
            guides: true,
            sticky: true,
            sticky_background: None,
            epoch: Instant::now(),
            seen_selection: 0,
            seen_expansion: 0,
            reveal: None,
            selection_cache: None,
            drop_hover: None,
            reorder_hover: None,
            edge_velocity: 0.,
            drag_ticking: false,
            _drag_task: None,
            edit: None,
            loading: HashMap::new(),
            _loading_task: None,
        }
    }

    /// Whether rows get a disclosure column (the chevron of a branch, blank
    /// for a leaf). `false` removes the column entirely: no reserved width,
    /// the indent stays per level. For trees whose branches show their state
    /// otherwise, such as folder icons that open and close.
    pub fn disclosure(self, show: bool) -> Self {
        self.disclosure_for(move |_| show)
    }

    /// [`Self::disclosure`] per row, for trees that mix rows that need a
    /// chevron (sections, headers) with rows that show their state in an
    /// icon. Rows without a column should be consistent among siblings so
    /// their content aligns.
    pub fn disclosure_for(mut self, f: impl Fn(&TreeRow<K>) -> bool + 'static) -> Self {
        self.disclosure = Rc::new(f);
        self
    }

    /// Space after the last row, inside the scrolling content.
    pub fn bottom_padding(mut self, padding: Rems) -> Self {
        self.bottom_padding = padding;
        self
    }

    /// The row height (default [`ROW_HEIGHT`]); it scales with the UI size.
    pub fn row_height(mut self, height: Rems) -> Self {
        self.row_height = height;
        self
    }

    pub fn indent_guides(mut self, show: bool) -> Self {
        self.guides = show;
        self
    }

    /// Pin the ancestors of the first visible row to the top.
    pub fn sticky_ancestors(mut self, show: bool) -> Self {
        self.sticky = show;
        self
    }

    /// The opaque colour behind pinned rows (default: the chrome surface).
    pub fn sticky_background(mut self, color: Hsla) -> Self {
        self.sticky_background = Some(color);
        self
    }

    /// Answers what dropping `items` on `target` would do. Without it, rows
    /// cannot be dropped. Selects drop-onto-target mode, replacing
    /// [`Self::reorder`].
    pub fn can_drop(
        mut self,
        f: impl Fn(&DropTarget<K>, &DraggedTreeItems<K>) -> DropEffect + 'static,
    ) -> Self {
        let external = self.onto().1;
        self.drop_mode = DropMode::Onto {
            can_drop: Some(Rc::new(f)),
            can_drop_external: external,
        };
        self
    }

    /// Reordering instead of dropping onto rows: drops land before, inside or
    /// after a row and report [`TreeEvent::Reorder`]; Alt+arrows move the
    /// cursor row (or the marked rows) among siblings, which takes over
    /// Alt+Left/Right from recursive collapse and expand (those stay on
    /// Alt-click and `*`). Replaces [`Self::can_drop`]; OS file drops are
    /// not accepted.
    pub fn reorder(mut self, config: ReorderConfig<K>) -> Self {
        self.drop_mode = DropMode::Reorder(config);
        self
    }

    /// Answers what dropping OS files on `target` would do (default: copy
    /// everywhere).
    pub fn can_drop_external(
        mut self,
        f: impl Fn(&DropTarget<K>, &[PathBuf]) -> DropEffect + 'static,
    ) -> Self {
        let can_drop = self.onto().0;
        self.drop_mode = DropMode::Onto {
            can_drop,
            can_drop_external: Some(Rc::new(f)),
        };
        self
    }

    /// The drop-onto callbacks, empty in reorder mode.
    fn onto(&self) -> (Option<CanDrop<K>>, Option<CanDropExternal<K>>) {
        match &self.drop_mode {
            DropMode::Onto {
                can_drop,
                can_drop_external,
            } => (can_drop.clone(), can_drop_external.clone()),
            DropMode::Reorder(_) => (None, None),
        }
    }

    fn reorder_config(&self) -> Option<ReorderConfig<K>> {
        match &self.drop_mode {
            DropMode::Reorder(config) => Some(config.clone()),
            DropMode::Onto { .. } => None,
        }
    }

    /// Validates the text of an inline edit: the message to show, if any.
    /// An edit with a message cannot be committed.
    pub fn validate_edit(
        mut self,
        f: impl Fn(&EditTarget<K>, &str) -> Option<SharedString> + 'static,
    ) -> Self {
        self.validate = Some(Rc::new(f));
        self
    }

    /// Marks rows as dimmed (cut, ignored).
    pub fn dimmed(mut self, f: impl Fn(&K) -> bool + 'static) -> Self {
        self.dimmed = Some(Rc::new(f));
        self
    }

    /// The text of an empty placeholder row under `parent` (`None`: the
    /// roots); the default is "Empty".
    pub fn empty_label(mut self, f: impl Fn(Option<&K>) -> SharedString + 'static) -> Self {
        self.empty_label = Some(Rc::new(f));
        self
    }

    pub fn model(&self) -> &TreeModel<K> {
        &self.model
    }

    pub fn scroll_handle(&self) -> &UniformListScrollHandle {
        &self.scroll
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    /// Changes the model, then queues any load requests and selection event
    /// and repaints.
    pub fn update_model<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut TreeModel<K>) -> R,
    ) -> R {
        let result = f(&mut self.model);
        self.sync(cx);
        result
    }

    /// Scrolls `key` into view, expanding its ancestors.
    pub fn scroll_to(&mut self, key: &K, cx: &mut Context<Self>) {
        self.model.reveal(key);
        self.reveal = Some(Reveal::Key(key.clone()));
        self.sync(cx);
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        for key in self.model.take_load_requests() {
            cx.emit(TreeEvent::LoadChildren(key));
        }
        if self.model.selection_revision() != self.seen_selection {
            self.seen_selection = self.model.selection_revision();
            cx.emit(TreeEvent::SelectionChanged);
        }
        let expansion = self.model.expansion_digest();
        if expansion != self.seen_expansion {
            self.seen_expansion = expansion;
            cx.emit(TreeEvent::ExpansionChanged);
        }
        self.track_loading(cx);
        cx.notify();
    }

    /// Notes which rows wait for children and wakes the view when the first
    /// one passes [`LOADING_DELAY`], so quick loads never flash a spinner.
    fn track_loading(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let waiting: Vec<K> = self
            .model
            .rows()
            .iter()
            .filter(|r| r.loading)
            .filter_map(|r| r.key.clone())
            .collect();
        self.loading.retain(|k, _| waiting.contains(k));
        for key in waiting {
            self.loading.entry(key).or_insert(now);
        }
        let due = self
            .loading
            .values()
            .filter_map(|since| LOADING_DELAY.checked_sub(now.duration_since(*since)))
            .filter(|left| !left.is_zero())
            .min();
        self._loading_task = due.map(|left| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(left).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
        });
    }

    fn row_px(&self, window: &Window) -> Pixels {
        self.row_height.to_pixels(window.rem_size())
    }

    fn page_rows(&self, window: &Window) -> usize {
        let h = self.scroll.viewport().size.height;
        ((h / self.row_px(window)) as usize)
            .saturating_sub(1)
            .max(1)
    }

    fn navigate(&mut self, movement: Move, extend: bool, window: &Window, cx: &mut Context<Self>) {
        let page = self.page_rows(window);
        self.model.navigate(movement, page, extend);
        self.reveal_cursor();
        self.sync(cx);
    }

    fn reveal_cursor(&mut self) {
        self.reveal = self.model.cursor().cloned().map(Reveal::Key);
    }

    fn cursor_row(&self) -> Option<&TreeRow<K>> {
        self.model
            .cursor()
            .and_then(|k| self.model.row_index(k))
            .and_then(|ix| self.model.row(ix))
    }

    fn confirm(&mut self, secondary: bool, cx: &mut Context<Self>) {
        let Some(row) = self.cursor_row() else { return };
        let Some(key) = row.key.clone() else { return };
        if row.is_branch() {
            self.model.toggle_expanded(&key);
            self.sync(cx);
        } else if secondary {
            cx.emit(TreeEvent::Secondary(key));
        } else {
            cx.emit(TreeEvent::Activate(key));
        }
    }

    fn with_cursor_key(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut TreeModel<K>, &K)) {
        if let Some(key) = self.cursor_row().and_then(|r| r.key.clone()) {
            f(&mut self.model, &key);
            self.reveal_cursor();
            self.sync(cx);
        }
    }

    fn click(
        &mut self,
        key: &K,
        e: &ClickEvent,
        sticky: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        let mods = e.modifiers();
        if mods.secondary(cx) {
            self.model.toggle_mark(key);
        } else if mods.shift {
            self.model.select_range(key);
        } else {
            self.model.select(key);
            let first = e.click_count() <= 1;
            match self.model.kind(key) {
                Some(NodeKind::Leaf) => {
                    cx.emit(if first {
                        TreeEvent::Activate(key.clone())
                    } else {
                        TreeEvent::Secondary(key.clone())
                    });
                }
                Some(_) if first => {
                    if mods.alt {
                        if self.model.is_expanded(key) {
                            self.model.collapse_recursive(key);
                        } else {
                            self.model.expand_recursive(key);
                        }
                    } else {
                        self.model.toggle_expanded(key);
                    }
                }
                _ => {}
            }
            if sticky && let Some(ix) = self.model.row_index(key) {
                let pinned = self.model.ancestors(ix, MAX_STICKY).len();
                self.scroll
                    .scroll_to_item_strict_with_offset(ix, ScrollStrategy::Top, pinned);
            }
        }
        self.sync(cx);
    }

    fn context_menu(
        &mut self,
        target: Option<&K>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        match target {
            Some(key) => {
                if !self.model.is_marked(key) {
                    self.model.select(key);
                }
            }
            None => {
                self.model.clear_selection();
            }
        }
        let selection = self.model.selected_keys();
        cx.emit(TreeEvent::ContextMenu {
            target: target.cloned(),
            selection,
            position,
        });
        self.sync(cx);
    }

    fn keyboard_context_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.model.cursor().and_then(|k| self.model.row_index(k)) else {
            return;
        };
        let viewport = self.scroll.viewport();
        let h = self.row_px(window);
        let y = viewport.top() + self.scroll.offset().y + h * (ix + 1) as f32;
        let y = y.clamp(viewport.top(), viewport.bottom());
        let key = self.model.cursor().cloned();
        self.context_menu(key.as_ref(), point(viewport.left() + h * 3., y), window, cx);
    }

    fn type_ahead(&mut self, text: &str, cx: &mut Context<Self>) {
        let now = self.epoch.elapsed().as_millis() as u64;
        if self.model.typeahead(text, now) {
            self.reveal_cursor();
            self.sync(cx);
        }
    }

    // ---- Inline edit -----------------------------------------------------

    /// Opens an inline rename on `key`, selecting the stem of a file name.
    pub fn begin_rename(&mut self, key: &K, window: &mut Window, cx: &mut Context<Self>) {
        let Some(label) = self.model.label(key).cloned() else {
            return;
        };
        let select = if matches!(self.model.kind(key), Some(NodeKind::Leaf)) {
            stem_len(&label)
        } else {
            label.len()
        };
        self.begin_edit(
            EditTarget::Rename(key.clone()),
            label.to_string(),
            select,
            window,
            cx,
        );
    }

    /// Opens an inline row to name a new node, first among `parent`'s
    /// children (`None`: the roots).
    pub fn begin_create(
        &mut self,
        parent: Option<K>,
        branch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.begin_edit(
            EditTarget::Create { parent, branch },
            String::new(),
            0,
            window,
            cx,
        );
    }

    fn begin_edit(
        &mut self,
        target: EditTarget<K>,
        text: String,
        select: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit = None;
        self.model.begin_edit(target.clone());
        let field = cx.new(|cx| TextArea::new(cx).single_line(true));
        field.update(cx, |field, cx| {
            field.set_text(text, cx);
            field.select_range(0..select, cx);
            field.set_intercept_navigation(true);
        });
        let handle = field.read(cx).focus_handle_ref().clone();
        let subscriptions = vec![
            cx.subscribe_in(
                &field,
                window,
                |this, _, event: &TextAreaEvent, window, cx| match event {
                    TextAreaEvent::Changed => this.revalidate(cx),
                    TextAreaEvent::Submit | TextAreaEvent::Navigate(NavKey::Enter) => {
                        this.commit_edit(true, window, cx)
                    }
                    TextAreaEvent::Navigate(NavKey::Escape) => this.cancel_edit(true, window, cx),
                    _ => {}
                },
            ),
            cx.on_blur(&handle, window, |this, window, cx| {
                // Leaving the field keeps what is valid, drops the rest.
                this.commit_edit(false, window, cx)
            }),
        ];
        self.reveal = Some(match &target {
            EditTarget::Rename(k) => Reveal::Key(k.clone()),
            EditTarget::Create { parent, .. } => Reveal::Create(parent.clone()),
        });
        self.edit = Some(EditSession {
            target,
            field,
            error: None,
            _subscriptions: subscriptions,
        });
        window.focus(&handle, cx);
        self.revalidate(cx);
        self.sync(cx);
    }

    fn revalidate(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &mut self.edit else {
            return;
        };
        let text = session.field.read(cx).text().trim().to_string();
        session.error = self
            .validate
            .as_ref()
            .filter(|_| !text.is_empty())
            .and_then(|v| v(&session.target, &text));
        cx.notify();
    }

    /// Commits the open edit if it is valid and changed; otherwise cancels
    /// it (an invalid one stays open while the field is focused).
    pub fn commit_edit(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = &self.edit else { return };
        let text = session.field.read(cx).text().trim().to_string();
        let target = session.target.clone();
        let unchanged = matches!(&target, EditTarget::Rename(k)
            if self.model.label(k).is_some_and(|l| **l == *text));
        if session.error.is_some() && refocus {
            return;
        }
        if text.is_empty() || unchanged || session.error.is_some() {
            self.cancel_edit(refocus, window, cx);
            return;
        }
        self.finish_edit(refocus, window, cx);
        cx.emit(TreeEvent::EditCommitted { target, text });
    }

    pub fn cancel_edit(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = &self.edit else { return };
        let target = session.target.clone();
        self.finish_edit(refocus, window, cx);
        cx.emit(TreeEvent::EditCancelled(target));
    }

    fn finish_edit(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.edit = None;
        self.model.end_edit();
        if refocus {
            window.focus(&self.focus, cx);
        }
        self.sync(cx);
    }

    pub fn is_editing(&self) -> bool {
        self.edit.is_some()
    }

    // ---- Drag and drop ---------------------------------------------------

    fn selection_items(&mut self) -> Rc<Vec<K>> {
        let revs = (self.model.revision(), self.model.selection_revision());
        match &self.selection_cache {
            Some((a, b, items)) if (*a, *b) == revs => items.clone(),
            _ => {
                let items = Rc::new(self.model.selected_keys());
                self.selection_cache = Some((revs.0, revs.1, items.clone()));
                items
            }
        }
    }

    /// Where a drop at row `ix` lands, and the closed branch under the
    /// pointer, if any.
    fn drop_target_at(&self, ix: Option<usize>) -> (DropTarget<K>, Option<K>) {
        let Some(row) = ix.and_then(|ix| self.model.row(ix)) else {
            return (DropTarget::Root, None);
        };
        match (&row.kind, &row.key) {
            (RowKind::Branch | RowKind::Section, Some(key)) => (
                DropTarget::Row(key.clone()),
                (!row.expanded).then(|| key.clone()),
            ),
            _ => {
                let parent = row
                    .parent
                    .and_then(|p| self.model.row(p))
                    .and_then(|p| p.key.clone());
                (parent.map_or(DropTarget::Root, DropTarget::Row), None)
            }
        }
    }

    fn drag_over(
        &mut self,
        position: Point<Pixels>,
        bounds: Bounds<Pixels>,
        alt: bool,
        effect_of: impl FnOnce(&DropTarget<K>) -> DropEffect,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !bounds.contains(&position) {
            self.clear_drag(cx);
            return;
        }
        let h = self.row_px(window);
        let rel = position.y - bounds.top() - self.scroll.offset().y;
        let ix = (rel >= px(0.)).then(|| (rel / h) as usize);
        let (target, closed) = self.drop_target_at(ix);
        let mut effect = effect_of(&target);
        if alt && effect == DropEffect::Move {
            effect = DropEffect::Copy;
        }
        let same = self
            .drop_hover
            .as_ref()
            .is_some_and(|d| d.target == target && d.effect == effect);
        if !same {
            let since = self
                .drop_hover
                .as_ref()
                .and_then(|d| d.closed_branch.as_ref())
                .filter(|(k, _)| Some(k) == closed.as_ref())
                .map_or_else(Instant::now, |(_, t)| *t);
            self.drop_hover = Some(DropHover {
                target,
                effect,
                closed_branch: closed.map(|k| (k, since)),
            });
            cx.notify();
        }
        self.edge_scroll(position, bounds, h, cx);
    }

    /// Auto-scroll near the top and bottom edges while dragging.
    fn edge_scroll(
        &mut self,
        position: Point<Pixels>,
        bounds: Bounds<Pixels>,
        row_height: Pixels,
        cx: &mut Context<Self>,
    ) {
        let edge = row_height * EDGE_ROWS;
        let from_top = position.y - bounds.top();
        let from_bottom = bounds.bottom() - position.y;
        self.edge_velocity = if from_top < edge {
            -(1. - from_top / edge).clamp(0., 1.) * MAX_SCROLL_STEP
        } else if from_bottom < edge {
            (1. - from_bottom / edge).clamp(0., 1.) * MAX_SCROLL_STEP
        } else {
            0.
        };
        self.ensure_drag_task(cx);
    }

    /// Reorder mode: the placement under the pointer, if it is valid.
    fn reorder_over(
        &mut self,
        position: Point<Pixels>,
        bounds: Bounds<Pixels>,
        payload: &DraggedTreeItems<K>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(config) = self.reorder_config() else {
            return;
        };
        if payload.tree != cx.entity_id() || !bounds.contains(&position) {
            self.clear_drag(cx);
            return;
        }
        let h = self.row_px(window);
        let rel = position.y - bounds.top() - self.scroll.offset().y;
        let ix = (rel >= px(0.)).then(|| (rel / h) as usize);
        let row = ix.and_then(|ix| self.model.row(ix).map(|r| (ix, r.clone())));
        let placement = match (ix, row) {
            // The empty area below the rows: the top level.
            (_, None) if ix.is_none_or(|ix| ix >= self.model.len()) => {
                Some((None, ReorderZone::Inside, None))
            }
            (_, Some((ix, row))) => match (&row.key, &row.kind) {
                (Some(key), RowKind::Leaf | RowKind::Branch) => {
                    let ratio = ((rel - h * ix as f32) / h).clamp(0., 1.);
                    let can_contain = self.model.can_contain(key);
                    let zone = zone_from_ratio(ratio, can_contain);
                    let (target, zone) = self.model.normalize_drop(key, zone);
                    let closed = (zone == ReorderZone::Inside && can_contain && !row.expanded)
                        .then(|| key.clone());
                    Some((Some(target), zone, closed))
                }
                _ => None,
            },
            _ => None,
        };
        let valid = placement
            .filter(|(target, zone, _)| (config.can_drop)(&payload.items, target.as_ref(), *zone));
        let hover = valid.map(|(target, zone, closed)| {
            let since = self
                .reorder_hover
                .as_ref()
                .and_then(|d| d.closed_branch.as_ref())
                .filter(|(k, _)| Some(k) == closed.as_ref())
                .map_or_else(Instant::now, |(_, t)| *t);
            ReorderHover {
                target,
                zone,
                closed_branch: closed.map(|k| (k, since)),
            }
        });
        let same = match (&self.reorder_hover, &hover) {
            (None, None) => true,
            (Some(a), Some(b)) => a.target == b.target && a.zone == b.zone,
            _ => false,
        };
        if !same {
            self.reorder_hover = hover;
            cx.notify();
        }
        self.edge_scroll(position, bounds, h, cx);
    }

    fn take_reorder(&mut self, cx: &mut Context<Self>) -> Option<(Option<K>, ReorderZone)> {
        let hover = self.reorder_hover.take();
        self.edge_velocity = 0.;
        cx.notify();
        hover.map(|h| (h.target, h.zone))
    }

    /// Alt+arrows: move the cursor row (with the marked rows, if it is one).
    fn reorder_key(&mut self, movement: ReorderKey, cx: &mut Context<Self>) {
        let (Some(config), Some(cursor)) = (self.reorder_config(), self.model.cursor().cloned())
        else {
            return;
        };
        if !(config.can_drag)(&cursor) {
            return;
        }
        let sources = match &config.sources {
            Some(f) => f(&cursor),
            None if self.model.is_marked(&cursor) => self.selection_items().to_vec(),
            None => vec![cursor.clone()],
        };
        let moving: std::collections::HashSet<K> = sources.iter().cloned().collect();
        let Some((target, zone)) = self.model.key_drop(&cursor, movement, &moving) else {
            return;
        };
        if (config.can_drop)(&sources, Some(&target), zone) {
            cx.emit(TreeEvent::Reorder {
                sources,
                target: Some(target),
                zone,
            });
        }
    }

    fn ensure_drag_task(&mut self, cx: &mut Context<Self>) {
        if self.drag_ticking {
            return;
        }
        self.drag_ticking = true;
        self._drag_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DRAG_TICK).await;
                let keep = this
                    .update(cx, |this, cx| this.drag_tick(cx))
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        }));
    }

    /// Auto-scroll at the edges and hover-to-expand; false once the drag is over.
    fn drag_tick(&mut self, cx: &mut Context<Self>) -> bool {
        if !cx.has_active_drag() {
            self.drag_ticking = false;
            self.clear_drag(cx);
            return false;
        }
        if self.edge_velocity != 0. {
            let mut offset = self.scroll.offset();
            let max = self.scroll.max_offset().y;
            offset.y = (offset.y - px(self.edge_velocity)).clamp(-max, px(0.));
            self.scroll.set_offset(offset);
            cx.notify();
        }
        let closed = |h: Option<&(K, Instant)>| {
            h.filter(|(_, since)| since.elapsed() >= HOVER_EXPAND)
                .map(|(k, _)| k.clone())
        };
        let due = closed(
            self.drop_hover
                .as_ref()
                .and_then(|d| d.closed_branch.as_ref()),
        )
        .or_else(|| {
            closed(
                self.reorder_hover
                    .as_ref()
                    .and_then(|d| d.closed_branch.as_ref()),
            )
        });
        if let Some(key) = due {
            if let Some(h) = &mut self.drop_hover {
                h.closed_branch = None;
            }
            if let Some(h) = &mut self.reorder_hover {
                h.closed_branch = None;
            }
            self.model.expand(&key);
            self.sync(cx);
        }
        true
    }

    fn clear_drag(&mut self, cx: &mut Context<Self>) {
        self.edge_velocity = 0.;
        let a = self.drop_hover.take().is_some();
        let b = self.reorder_hover.take().is_some();
        if a || b {
            cx.notify();
        }
    }

    fn take_drop(&mut self, cx: &mut Context<Self>) -> Option<(DropTarget<K>, DropEffect)> {
        let hover = self.drop_hover.take();
        self.edge_velocity = 0.;
        cx.notify();
        hover
            .filter(|h| h.effect != DropEffect::None)
            .map(|h| (h.target, h.effect))
    }

    // ---- Rendering -------------------------------------------------------

    fn scroll_into_view(&mut self) {
        let Some(reveal) = self.reveal.take() else {
            return;
        };
        let ix = match reveal {
            Reveal::Key(k) => self.model.row_index(&k),
            Reveal::Create(parent) => match parent {
                None => Some(0),
                Some(p) => self.model.row_index(&p).map(|i| i + 1),
            },
        };
        if let Some(ix) = ix {
            let pinned = if self.sticky {
                self.model.ancestors(ix, MAX_STICKY).len()
            } else {
                0
            };
            self.scroll
                .scroll_to_item_with_offset(ix, ScrollStrategy::Nearest, pinned);
        }
    }

    fn placeholder_content(
        &self,
        parent: Option<K>,
        placeholder: &Placeholder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = h_flex().gap_1p5().text_role(TextRole::Ui);
        match placeholder {
            Placeholder::Loading => row
                .child(Spinner::new())
                .child(Label::new("Loading…").color(TextColor::Muted))
                .into_any_element(),
            Placeholder::Empty => {
                let text = match &self.empty_label {
                    Some(f) => f(parent.as_ref()),
                    None => "Empty".into(),
                };
                row.child(Label::new(text).color(TextColor::Muted))
                    .into_any_element()
            }
            Placeholder::Error(message) => {
                let c = cx.theme().colors.clone();
                row.min_w_0()
                    .child(
                        Label::new(message.to_string())
                            .color(TextColor::Muted)
                            .truncate(),
                    )
                    .child(
                        div()
                            .id("tree-retry")
                            .flex_none()
                            .cursor_pointer()
                            .text_color(c.text.accent)
                            .child("Retry")
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                cx.stop_propagation();
                                cx.emit(TreeEvent::Retry(parent.clone()));
                            })),
                    )
                    .into_any_element()
            }
        }
    }

    fn row_element(
        &mut self,
        ix: usize,
        sticky: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(row) = self.model.row(ix).cloned() else {
            return div().into_any_element();
        };
        let c = cx.theme().colors.clone();
        let height = self.row_height;
        let key = row.key.clone();
        let is_cursor = key.as_ref().is_some_and(|k| self.model.cursor() == Some(k));
        let marked = key.as_ref().is_some_and(|k| self.model.is_marked(k));
        let tree_focused = self.focus.contains_focused(window, cx);
        // The cursor ring is for keyboard navigation only, not after a click.
        let keyboard = window.last_input_was_keyboard();
        let drop_target = self.drop_hover.as_ref().is_some_and(|h| {
            h.effect != DropEffect::None
                && matches!((&h.target, &key), (DropTarget::Row(t), Some(k)) if t == k)
        });
        let reorder_mark = self
            .reorder_hover
            .as_ref()
            .filter(|h| !sticky && h.target.is_some() && h.target == key)
            .map(|h| h.zone);
        let drop_target = drop_target || reorder_mark == Some(ReorderZone::Inside);
        let dimmed = match (&key, &self.dimmed) {
            (Some(k), Some(f)) => f(k),
            _ => false,
        };
        let edit = (row.editing || matches!(row.kind, RowKind::Create { .. }))
            .then(|| {
                self.edit.as_ref().map(|s| RowEdit {
                    field: s.field.clone(),
                    error: s.error.clone(),
                })
            })
            .flatten();
        let state = RowState {
            selected: is_cursor,
            marked,
            focused: tree_focused,
            drop_target,
            dimmed,
            editing: edit.is_some(),
            edit,
            sticky,
            loading: row.loading
                && key
                    .as_ref()
                    .and_then(|k| self.loading.get(k))
                    .is_some_and(|since| since.elapsed() >= LOADING_DELAY),
        };
        let content = match &row.kind {
            RowKind::Placeholder {
                parent,
                placeholder,
            } => self.placeholder_content(parent.clone(), placeholder, cx),
            _ => (self.render_row.clone())(&row, state, window, cx),
        };

        // Section headers (Git's Staged and Unstaged) sit flush with the
        // panel: no leading pad, and a column only as wide as the chevron,
        // so their chevron lines up with the panel section header's.
        let flush = row.kind == RowKind::Section;
        let lead = if flush {
            rems(INDENT.0 * row.depth as f32)
        } else {
            rems(PAD.0 + INDENT.0 * row.depth as f32)
        };
        let disclosure = (self.disclosure)(&row).then(|| {
            div()
                .flex_none()
                .when(flush, |el| el.w(IconSize::XSmall.rems()))
                .when(!flush, |el| el.w(INDENT))
                .h_flex()
                .justify_center()
                .when(row.is_branch(), |el| {
                    el.child(
                        Icon::new(if row.expanded {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .size(IconSize::XSmall)
                        .color(TextColor::Muted),
                    )
                })
        });

        let prefix = if sticky { "tree-sticky" } else { "tree-row" };
        let id = ElementId::NamedInteger(SharedString::new_static(prefix), ix as u64);
        let highlight = is_cursor || marked;
        let hover = c.ghost.hover;
        let brand = cx.theme().status(Tone::Brand);
        let dragging = cx.has_active_drag();
        let mut el = h_flex()
            .id(id)
            .role(Role::TreeItem)
            .aria_label(SharedString::from(row.full_label()))
            .aria_selected(highlight)
            .when(row.is_branch(), |el| el.aria_expanded(row.expanded))
            .when(is_cursor, |el| el.aria_active_descendant())
            .w_full()
            .h(height)
            .flex_none()
            .pl(lead)
            .pr_1()
            .gap_1()
            .rounded(radius::MD)
            .border_1()
            .border_color(gpui::transparent_black())
            .text_role(TextRole::Ui)
            .text_color(if highlight {
                c.text.default
            } else {
                c.text.row
            })
            .when(highlight, |el| el.bg(c.ghost.selected))
            .when(is_cursor && tree_focused && keyboard, |el| {
                el.border_color(c.border.focused)
            })
            .when(!highlight && !dragging && key.is_some(), |el| {
                el.hover(move |s| s.bg(hover))
            })
            .when(drop_target, |el| {
                el.bg(brand.background).border_color(brand.border)
            })
            .when(
                matches!(reorder_mark, Some(ReorderZone::Before | ReorderZone::After)),
                |el| {
                    let before = reorder_mark == Some(ReorderZone::Before);
                    el.child(
                        div()
                            .absolute()
                            .left(lead)
                            .right_1()
                            .h(px(2.))
                            .rounded_full()
                            .bg(brand.border)
                            .when(before, |l| l.top(px(-1.)))
                            .when(!before, |l| l.bottom(px(-1.))),
                    )
                },
            )
            .children(disclosure)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_flex()
                    .when(dimmed, |el| el.opacity(0.55))
                    .child(content),
            );

        if let Some(key) = key.filter(|_| !row.editing) {
            let click_key = key.clone();
            let menu_key = key.clone();
            el = el
                .cursor_pointer()
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    this.click(&click_key, e, sticky, window, cx)
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.context_menu(Some(&menu_key), e.position, window, cx);
                    }),
                );
            let reorder = self.reorder_config();
            let draggable = match &reorder {
                Some(config) => {
                    matches!(row.kind, RowKind::Leaf | RowKind::Branch) && (config.can_drag)(&key)
                }
                None => row.kind != RowKind::Section,
            };
            if draggable {
                let items = match reorder.as_ref().and_then(|c| c.sources.as_ref()) {
                    Some(sources) => Rc::new(sources(&key)),
                    None if self.model.is_marked(&key) => self.selection_items(),
                    None => Rc::new(vec![key.clone()]),
                };
                let payload = DraggedTreeItems {
                    tree: cx.entity_id(),
                    origin: key,
                    label: SharedString::from(row.label.to_string()),
                    items,
                };
                el = el.on_drag(payload, |payload, _, _, cx| {
                    let (label, count) = (payload.label.clone(), payload.items.len());
                    cx.new(|_| DragPreview { label, count })
                });
            }
        }

        if sticky {
            let bg = self.sticky_background.unwrap_or(c.surface.chrome);
            div().w_full().h(height).bg(bg).child(el).into_any_element()
        } else {
            el.into_any_element()
        }
    }

    /// The indent guides and pinned rows for this frame of the list.
    pub(super) fn decoration(
        &mut self,
        frame: Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let rem = window.rem_size();
        let indent = INDENT.to_pixels(rem);
        let style = GuideStyle {
            indent,
            left: PAD.to_pixels(rem) + indent / 2.,
            color: c.border.variant,
            active: c.border.default,
        };
        let len = self.model.len();
        let mut lines = Vec::new();
        if self.guides {
            let rows = self.model.rows();
            let found = super::decoration::visible_guides(
                |r| {
                    rows[r.start.min(len)..r.end.min(len)]
                        .iter()
                        .map(|row| row.depth)
                        .collect()
                },
                &frame,
            );
            let active = self
                .model
                .active_folder_row()
                .map(|f| (rows[f].depth, f + 1));
            lines = guide_lines(&found, &frame, &style, active);
        }

        let mut sticky = Vec::new();
        let mut sticky_lines = Vec::new();
        if self.sticky && len > 0 {
            let h = frame.item_height;
            let cap = ((frame.bounds.size.height / h / 3.) as usize).clamp(1, MAX_STICKY);
            let scroll_rows = -frame.scroll_offset.y / h;
            let stack = {
                let model = &self.model;
                guides::sticky_rows(
                    scroll_rows,
                    len,
                    cap,
                    |r| model.ancestors(r, cap),
                    |r| model.rows()[r].end,
                )
            };
            let origin = point(
                frame.bounds.origin.x,
                frame.bounds.origin.y - frame.scroll_offset.y,
            );
            let space = size(
                gpui::AvailableSpace::Definite(frame.bounds.size.width),
                gpui::AvailableSpace::Definite(h),
            );
            // Innermost first: the outer rows end up on top.
            for s in stack.iter().rev() {
                let top = origin.y + h * s.top;
                let mut element = self.row_element(s.row, true, window, cx);
                element.layout_as_root(space, window, cx);
                element.prepaint_at(point(origin.x, top), window, cx);
                sticky.push(element);
                for x in 0..self.model.rows()[s.row].depth {
                    sticky_lines.push(super::decoration::Line {
                        bounds: Bounds::new(
                            point(origin.x + style.left + style.indent * x as f32, top),
                            size(px(1.), h),
                        ),
                        color: style.color,
                    });
                }
            }
        }
        DecorationElement {
            lines,
            sticky,
            sticky_lines,
        }
        .into_any_element()
    }
}

impl<K: TreeKey> Render for TreeView<K> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
        let c = cx.theme().colors.clone();
        self.scroll_into_view();
        let entity = cx.entity();
        let root_target = matches!(
            &self.drop_hover,
            Some(DropHover { target: DropTarget::Root, effect, .. }) if *effect != DropEffect::None
        ) || matches!(
            &self.reorder_hover,
            Some(ReorderHover { target: None, .. })
        );
        let mut list = uniform_list(
            "rows",
            self.model.len(),
            cx.processor(|this, range: Range<usize>, window, cx| {
                range
                    .map(|ix| this.row_element(ix, false, window, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full()
        .pb(self.bottom_padding);
        if self.guides || self.sticky {
            list = list.with_decoration(TreeDecoration { entity });
        }
        let _ = window;

        div()
            .id(self.id.clone())
            .role(Role::Tree)
            .key_context(
                match (self.edit.is_some(), self.reorder_config().is_some()) {
                    (false, false) => "TreeView",
                    (true, false) => "TreeView editing",
                    (false, true) => "TreeView reorder",
                    (true, true) => "TreeView reorder editing",
                },
            )
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .border_1()
            .border_color(if root_target {
                cx.theme().status(Tone::Brand).border
            } else {
                gpui::transparent_black()
            })
            .on_action(
                cx.listener(|this, _: &SelectNext, w, cx| this.navigate(Move::Next, false, w, cx)),
            )
            .on_action(cx.listener(|this, _: &SelectPrevious, w, cx| {
                this.navigate(Move::Previous, false, w, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectPageDown, w, cx| {
                this.navigate(Move::PageDown, false, w, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectPageUp, w, cx| {
                this.navigate(Move::PageUp, false, w, cx)
            }))
            .on_action(
                cx.listener(|this, _: &SelectFirst, w, cx| {
                    this.navigate(Move::First, false, w, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &SelectLast, w, cx| this.navigate(Move::Last, false, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ExtendNext, w, cx| this.navigate(Move::Next, true, w, cx)),
            )
            .on_action(cx.listener(|this, _: &ExtendPrevious, w, cx| {
                this.navigate(Move::Previous, true, w, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ExtendFirst, w, cx| this.navigate(Move::First, true, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ExtendLast, w, cx| this.navigate(Move::Last, true, w, cx)),
            )
            .on_action(cx.listener(|this, _: &CollapseOrParent, _, cx| {
                this.model.collapse_or_parent();
                this.reveal_cursor();
                this.sync(cx);
            }))
            .on_action(cx.listener(|this, _: &ExpandOrFirstChild, _, cx| {
                this.model.expand_or_first_child();
                this.reveal_cursor();
                this.sync(cx);
            }))
            .on_action(cx.listener(|this, _: &ExpandRecursive, _, cx| {
                this.with_cursor_key(cx, |m, k| {
                    m.expand_recursive(k);
                });
            }))
            .on_action(cx.listener(|this, _: &CollapseRecursive, _, cx| {
                this.with_cursor_key(cx, |m, k| {
                    m.collapse_recursive(k);
                });
            }))
            .on_action(cx.listener(|this, _: &ExpandSiblings, _, cx| {
                this.with_cursor_key(cx, |m, k| {
                    m.expand_siblings(k);
                });
            }))
            .on_action(
                cx.listener(|this, _: &ReorderUp, _, cx| this.reorder_key(ReorderKey::Up, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ReorderDown, _, cx| this.reorder_key(ReorderKey::Down, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ReorderIn, _, cx| this.reorder_key(ReorderKey::In, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ReorderOut, _, cx| this.reorder_key(ReorderKey::Out, cx)),
            )
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                this.model.select_all();
                this.sync(cx);
            }))
            .on_action(cx.listener(|this, _: &ClearSelection, _, cx| {
                this.model.clear_marks();
                this.sync(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleMark, _, cx| {
                this.with_cursor_key(cx, |m, k| {
                    m.toggle_mark(k);
                });
            }))
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(false, cx)))
            .on_action(cx.listener(|this, _: &ConfirmSecondary, _, cx| this.confirm(true, cx)))
            .on_action(
                cx.listener(|this, _: &ShowContextMenu, w, cx| this.keyboard_context_menu(w, cx)),
            )
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                let m = e.keystroke.modifiers;
                if this.edit.is_some() || m.control || m.alt || m.platform || m.function {
                    return;
                }
                if let Some(text) = e.keystroke.key_char.as_deref()
                    && !text.is_empty()
                    && text.chars().all(|ch| !ch.is_control())
                    && !(text == " " && this.model.cursor().is_none())
                {
                    this.type_ahead(text, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    this.context_menu(None, e.position, window, cx)
                }),
            )
            .on_drag_move::<DraggedTreeItems<K>>(cx.listener(
                |this, e: &DragMoveEvent<DraggedTreeItems<K>>, window, cx| {
                    let payload = e.drag(cx).clone();
                    if this.reorder_config().is_some() {
                        this.reorder_over(e.event.position, e.bounds, &payload, window, cx);
                        return;
                    }
                    let can_drop = this.onto().0;
                    this.drag_over(
                        e.event.position,
                        e.bounds,
                        e.event.modifiers.alt,
                        |t| {
                            can_drop
                                .as_ref()
                                .map_or(DropEffect::None, |f| f(t, &payload))
                        },
                        window,
                        cx,
                    );
                },
            ))
            .on_drag_move::<ExternalPaths>(cx.listener(
                |this, e: &DragMoveEvent<ExternalPaths>, window, cx| {
                    let can_drop = this.onto().1;
                    if this.reorder_config().is_some() {
                        return;
                    }
                    let paths = e.drag(cx).paths().to_vec();
                    this.drag_over(
                        e.event.position,
                        e.bounds,
                        false,
                        |t| can_drop.as_ref().map_or(DropEffect::Copy, |f| f(t, &paths)),
                        window,
                        cx,
                    );
                },
            ))
            .on_drop(cx.listener(|this, items: &DraggedTreeItems<K>, _, cx| {
                if this.reorder_config().is_some() {
                    if let Some((target, zone)) = this.take_reorder(cx) {
                        cx.emit(TreeEvent::Reorder {
                            sources: items.items.to_vec(),
                            target,
                            zone,
                        });
                    }
                    return;
                }
                if let Some((target, effect)) = this.take_drop(cx) {
                    cx.emit(TreeEvent::Drop {
                        target,
                        items: items.items.to_vec(),
                        effect,
                    });
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some((target, _)) = this.take_drop(cx) {
                    cx.emit(TreeEvent::DropExternal {
                        target,
                        paths: paths.paths().to_vec(),
                    });
                }
            }))
            .text_color(c.text.default)
            .child(list)
    }
}
