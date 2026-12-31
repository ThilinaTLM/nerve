//! `LogView`: a terminal-style view of a [`LogWindow`]. A `list` of the
//! command and one row per line, with ANSI colours from the transcript's
//! output parser, clickable HTTP(S) links and the shared scrollbar:
//!
//! - long lines wrap; with wrapping off (context menu, remembered for the
//!   next output) the lines scroll sideways;
//! - it follows new output while the reader is at the end;
//! - a scroll up stops following, reaching the end again resumes it;
//! - it scrolls on past the last line, like a code editor, so the line can be
//!   moved clear of the host's floating controls (`scroll.rs`);
//! - near the top it loads earlier output, keeping the reader's place;
//! - the host's floating toolbar gets buttons that jump to the start and to
//!   the latest output ([`LogView::navigation`]);
//! - drag-select spans lines (double-click a word, triple-click a line), and
//!   Copy copies the visible text; right-click copies the selection, line,
//!   command or loaded output, or opens a link under the pointer.
//!
//! The view does not own the window: the host creates it (and chooses when
//! it is active), so a command's output tab can reuse the view with another
//! [`LogSource`].

mod menu;
mod rows;
mod scroll;
mod select;
mod window;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, ElementId, Entity, FocusHandle, FollowMode,
    InteractiveElement, InteractiveText, IntoElement, KeyDownEvent, ListAlignment, ListState,
    ParentElement, Pixels, Point, Render, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, StyledText, Subscription, TextRun, UnderlineStyle, WeakEntity, Window, div, list,
    point, prelude::FluentBuilder, px, rems,
};
use nerve_ui::components::log_window::{LogLevel, LogLine};
use nerve_ui::components::{
    Button, ButtonStyle, FLOATING_INSET, FloatingLayer, FloatingNotice, FloatingToolbarButton,
    FloatingToolbarReveals, ScrollableHandle, ScrollbarExt, code_width, floating_toolbar_height,
};
use nerve_ui::prelude::*;
use nerve_ui::selection::{
    PointerHandler, PointerLayer, RowScope, Selectable, SourceMap, TextKind, TextSlot,
    set_current_row,
};

pub use self::rows::{Row, RowKey, RowMap};
use self::scroll::LogScroll;
pub use self::window::{LogFuture, LogSource, LogWindow};
use super::transcript::{find_urls, terminal_line, visible_text};
use crate::local_storage::LocalStorage;

/// Terminal rows (`--terminal-line-height`, as tool output).
const ROW_HEIGHT: gpui::Rems = rems(1.0625);
/// Space beside the lines.
const SIDE_PADDING: gpui::Rems = rems(0.75);
/// How far beyond the viewport rows are laid out.
const OVERDRAW: Pixels = px(200.);
/// Whether long lines wrap in the next view that opens (`LocalStorage`).
const WRAP_KEY: &str = "output.wrapLines";
/// Within this distance of the top, earlier output loads.
const TOP_THRESHOLD: Pixels = px(48.);

/// Where the reader is, for the navigation buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    at_start: bool,
    at_latest: bool,
}

pub struct LogView {
    id: SharedString,
    logs: Entity<LogWindow>,
    /// Shown above the first line once the start of the output is loaded.
    command: Option<SharedString>,
    empty_label: SharedString,
    list: ListState,
    /// `list` with the room below its last line.
    scroll: LogScroll,
    /// What [`Self::navigation`] last drew.
    shown_place: Cell<Option<Place>>,
    /// The rows `list` knows, see [`Self::sync_rows`].
    rows: Vec<RowKey>,
    /// The window's revision and rows at the last [`Self::sync_rows`].
    synced: Option<(u64, RowMap)>,
    /// Rows came since they last got estimated heights.
    estimate: bool,
    /// The list's width at its last layout.
    list_width: Rc<Cell<Pixels>>,
    /// Long lines wrap instead of scrolling sideways.
    wrap: bool,
    side_scroll: ScrollHandle,
    /// The width of the widest line at a rem size, while lines do not wrap.
    line_width: Option<(Pixels, Pixels)>,
    focus: FocusHandle,
    /// Text selection across lines (`select.rs`).
    select: crate::views::row_select::RowSelect<RowKey>,
    /// The context menu (`menu.rs`).
    menu: menu::MenuState,
    /// The log list's bounds, to anchor the keyboard-opened menu.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The link under the pointer: its line key and index in that line's
    /// links. Only that URL is underlined while the pointer is over it.
    hovered_link: Option<(String, usize)>,
    _logs: Subscription,
}

impl LogView {
    pub fn new(
        id: impl Into<SharedString>,
        logs: Entity<LogWindow>,
        cx: &mut Context<Self>,
    ) -> Self {
        let observed = cx.observe(&logs, |this, _, cx| {
            this.sync_rows(cx);
            cx.notify();
        });
        let list = ListState::new(0, ListAlignment::Top, OVERDRAW);
        list.set_follow_mode(FollowMode::Tail);
        Self {
            id: id.into(),
            logs,
            command: None,
            empty_label: "No output yet.".into(),
            scroll: LogScroll::new(list.clone()),
            shown_place: Cell::new(None),
            list,
            rows: Vec::new(),
            synced: None,
            estimate: false,
            list_width: Rc::default(),
            wrap: LocalStorage::get(cx, WRAP_KEY).unwrap_or(true),
            side_scroll: ScrollHandle::new(),
            line_width: None,
            focus: cx.focus_handle().tab_stop(true),
            select: crate::views::row_select::RowSelect::new(),
            menu: menu::MenuState::new(cx),
            bounds: Rc::new(Cell::new(Bounds::default())),
            hovered_link: None,
            _logs: observed,
        }
    }

    /// The command shown above the first line.
    pub fn command(mut self, command: impl Into<SharedString>) -> Self {
        self.command = Some(command.into());
        self
    }

    pub fn set_command(&mut self, command: Option<SharedString>, cx: &mut Context<Self>) {
        if self.command != command {
            self.command = command;
            self.line_width = None;
            cx.notify();
        }
    }

    pub fn empty_label(mut self, label: impl Into<SharedString>) -> Self {
        self.empty_label = label.into();
        self
    }

    fn row_map(&self, cx: &gpui::App) -> RowMap {
        let logs = self.logs.read(cx);
        RowMap {
            retention: !logs.state().has_more_before() && logs.state().truncated,
            command: !logs.state().has_more_before() && self.command.is_some(),
            empty: logs.state().is_empty() && logs.error().is_none(),
            lines: logs.state().len(),
            error: logs.error().is_some(),
        }
    }

    /// The command as it is shown and selected.
    fn command_text(&self) -> &str {
        self.command.as_deref().unwrap_or_default().trim_end()
    }

    /// Tells the list which rows came and went, so a reader away from the
    /// end keeps their place.
    fn sync_rows(&mut self, cx: &gpui::App) {
        let map = self.row_map(cx);
        let logs = self.logs.read(cx);
        let now = (logs.revision(), map);
        if self.synced == Some(now) {
            return;
        }
        self.synced = Some(now);
        self.hovered_link = None;
        self.line_width = None;
        let mut lines = logs.state().iter();
        let rows = (0..map.count())
            .filter_map(|ix| {
                Some(match map.at(ix) {
                    Row::Retention => RowKey::Retention,
                    Row::Command => RowKey::Command,
                    Row::Empty => RowKey::Empty,
                    Row::Line(_) => RowKey::Line(lines.next()?.key.clone()),
                    Row::Error => RowKey::Error,
                })
            })
            .collect::<Vec<_>>();
        for (range, count) in rows::changes(&self.rows, &rows) {
            self.list.splice(range, count);
        }
        self.rows = rows;
        self.estimate = true;
    }

    fn toggle_wrap(&mut self, cx: &mut Context<Self>) {
        self.wrap = !self.wrap;
        LocalStorage::set(cx, WRAP_KEY, &self.wrap);
        self.side_scroll.set_offset(Point::default());
        self.list.remeasure();
        cx.notify();
    }

    /// Goes to the first line. Output that is not loaded yet pages in on
    /// the way, until the reader scrolls.
    fn jump_to_start(&mut self, cx: &mut Context<Self>) {
        self.scroll.seek_start();
        cx.notify();
    }

    /// Before each layout: stays at the top while [`Self::jump_to_start`]
    /// pages in earlier output.
    fn keep_seeking_start(&mut self, cx: &gpui::App) {
        let logs = self.logs.read(cx);
        let done = !logs.state().has_more_before() || logs.earlier_error().is_some();
        self.scroll.hold_start(done);
    }

    fn jump_to_latest(&mut self, cx: &mut Context<Self>) {
        self.scroll.stop_seeking();
        self.list.set_follow_mode(FollowMode::Tail);
        self.logs.update(cx, |logs, cx| logs.jump_to_latest(cx));
        cx.notify();
    }

    /// Loads earlier output while the reader is near the top, or the lines
    /// do not fill the viewport.
    fn load_earlier_if_near_top(&mut self, cx: &mut Context<Self>) {
        let max = self.list.max_offset_for_scrollbar().y;
        let offset = if self.list.is_following_tail() {
            max
        } else {
            -self.list.scroll_px_offset_for_scrollbar().y
        };
        let laid_out = self.list.viewport_bounds().size.height > px(0.);
        let logs = self.logs.read(cx);
        let can_load = laid_out
            && logs.state().has_more_before()
            && logs.earlier_error().is_none()
            && !logs.loading_earlier()
            && !logs.loading();
        if can_load && offset <= TOP_THRESHOLD {
            let logs = self.logs.clone();
            cx.defer(move |cx| logs.update(cx, |logs, cx| logs.load_earlier(cx)));
        }
    }

    /// The width that shows every loaded line whole.
    fn full_width(&mut self, window: &Window, cx: &gpui::App) -> Pixels {
        let rem = window.rem_size();
        if let Some((at, width)) = self.line_width
            && at == rem
        {
            return width;
        }
        let command = self.command_text().lines().map(|line| format!("$ {line}"));
        let lines = self.logs.read(cx).state().iter();
        let lines = lines.map(|line| visible_text(&line.text)).chain(command);
        let width = code_width(lines, window) + (SIDE_PADDING.to_pixels(rem) * 2.).ceil();
        self.line_width = Some((rem, width));
        width
    }

    /// Adds the log's notices to the host's floating layer. The host needs
    /// no observer: this view is inside it, so it renders whenever this one
    /// does.
    pub fn notices(&self, mut layer: FloatingLayer, cx: &mut Context<Self>) -> FloatingLayer {
        let logs = self.logs.read(cx);
        if logs.loading_earlier() {
            layer = layer.bottom_start(FloatingNotice::new(
                "log-earlier",
                "Loading earlier output…",
            ));
        }
        if let Some(message) = logs.earlier_error().map(str::to_string) {
            let logs = self.logs.clone();
            layer = layer.bottom_start(
                FloatingNotice::new(
                    "log-earlier-error",
                    format!("Could not load earlier output: {message}"),
                )
                .warning()
                .action(
                    Button::new("log-earlier-retry", "Retry")
                        .style(ButtonStyle::Ghost)
                        .on_click(move |_, _, cx| {
                            logs.update(cx, |logs, cx| logs.load_earlier(cx))
                        }),
                ),
            );
        }
        layer
    }

    /// Jumps to the start and the end, for the end of the host's toolbar.
    /// Each shows while the reader is not there already.
    pub fn navigation(&self, cx: &mut Context<Self>) -> FloatingToolbarReveals {
        let place = self.place(cx);
        self.shown_place.set(Some(place));
        let id = SharedString::from(format!("{}-navigation", self.id));
        FloatingToolbarReveals::new(id, "Output navigation")
            .button(
                !place.at_start,
                FloatingToolbarButton::new("log-start", "Jump to start of output")
                    .icon(IconName::ArrowUp)
                    .on_click(cx.listener(|this, _, _, cx| this.jump_to_start(cx))),
            )
            .button(
                !place.at_latest,
                FloatingToolbarButton::new("log-latest", "Jump to latest output")
                    .icon(IconName::ArrowDown)
                    .on_click(cx.listener(|this, _, _, cx| this.jump_to_latest(cx))),
            )
    }

    fn place(&self, cx: &gpui::App) -> Place {
        let state = self.logs.read(cx).state();
        // Output that fits has no start to go to, also when it is scrolled
        // clear of the controls.
        let fits = self.list.max_offset_for_scrollbar().y <= px(0.);
        Place {
            at_start: !state.has_more_before() && (fits || self.scroll.offset().y >= px(0.)),
            at_latest: state.following && self.list.is_following_tail(),
        }
    }

    fn row(&self, ix: usize, view: &WeakEntity<Self>, cx: &mut gpui::App) -> AnyElement {
        let map = self.row_map(cx);
        if ix >= map.count() {
            return div().into_any_element();
        }
        let c = cx.theme().colors.clone();
        let base = div()
            .w_full()
            .min_h(ROW_HEIGHT)
            .px(SIDE_PADDING)
            // Here, because `list` does not pass its text style on.
            .text_role(TextRole::Code)
            // Part of the rows, so it scrolls with them.
            .when(ix == 0, |el| el.pt_3())
            .when(ix + 1 == map.count(), |el| el.pb_3())
            .when(!self.wrap, |el| el.whitespace_nowrap());
        match map.at(ix) {
            Row::Retention => base
                .text_color(c.text.muted)
                .font_family(nerve_ui::style::FONT_SANS)
                .child("Earlier output is no longer retained.")
                .into_any_element(),
            Row::Command => {
                let text = SharedString::from(self.command_text().to_string());
                let styled = StyledText::new(text.clone());
                let layout = styled.layout().clone();
                let body = selectable(styled.into_any_element(), layout, text, cx);
                base.flex()
                    .text_color(c.text.default)
                    .child(div().flex_none().whitespace_nowrap().child("$ "))
                    .child(div().flex_1().min_w_0().child(body))
                    .into_any_element()
            }
            Row::Empty => base
                .text_color(c.text.muted)
                .child(if self.logs.read(cx).state().loaded {
                    self.empty_label.clone()
                } else {
                    "Loading output…".into()
                })
                .into_any_element(),
            Row::Error => {
                let logs = self.logs.clone();
                let message = self.logs.read(cx).error().unwrap_or_default().to_string();
                base.text_color(c.destructive.fg)
                    .font_family(nerve_ui::style::FONT_SANS)
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(SharedString::from(format!(
                                "Could not load output: {message}"
                            )))
                            .child(
                                Button::new("log-retry", "Retry")
                                    .style(ButtonStyle::Ghost)
                                    .on_click(move |_, _, cx| {
                                        logs.update(cx, |logs, cx| logs.jump_to_latest(cx))
                                    }),
                            ),
                    )
                    .into_any_element()
            }
            Row::Line(ix) => {
                let (line_key, raw_text, line_tone) = {
                    let logs = self.logs.read(cx);
                    let Some(line) = logs.state().line(ix) else {
                        return base.into_any_element();
                    };
                    (line.key.clone(), line.text.clone(), tone(line, &c))
                };
                let (text, mut runs) = terminal_line(&raw_text, line_tone, &c);
                let links = find_urls(&text);
                if let Some(link) = self
                    .hovered_link
                    .as_ref()
                    .filter(|(key, _)| key == &line_key)
                    .and_then(|(_, ix)| links.get(*ix))
                {
                    runs = underline_range(runs, link.range.clone());
                }
                let styled = StyledText::new(text.clone()).with_runs(runs);
                let layout = styled.layout().clone();
                let body = if links.is_empty() {
                    styled.into_any_element()
                } else {
                    let ranges: Vec<std::ops::Range<usize>> =
                        links.iter().map(|link| link.range.clone()).collect();
                    let click_layout = layout.clone();
                    let id = ElementId::Name(format!("{}-line-{}", self.id, line_key).into());
                    let hover_links = links.clone();
                    let hover_line = line_key.clone();
                    let hover_view = view.clone();
                    let leave_line = line_key.clone();
                    let leave_view = view.clone();
                    div()
                        .id(id.clone())
                        // `InteractiveText` shows the pointing hand over links
                        // and reports the hovered character; the wrapper handles
                        // clicks and leaving the row, so a fast tap is not lost.
                        .child(
                            InteractiveText::new(id, styled)
                                .on_click(ranges, |_, _, _| {})
                                .on_hover(move |hovered, _, _, cx| {
                                    let next = hovered
                                        .and_then(|ix| {
                                            hover_links
                                                .iter()
                                                .position(|link| link.range.contains(&ix))
                                        })
                                        .map(|ix| (hover_line.clone(), ix));
                                    let _ = hover_view.update(cx, |view, cx| {
                                        if view.hovered_link != next {
                                            view.hovered_link = next;
                                            cx.notify();
                                        }
                                    });
                                }),
                        )
                        .on_hover(move |hovered: &bool, _, cx| {
                            if !hovered {
                                let _ = leave_view.update(cx, |view, cx| {
                                    if view
                                        .hovered_link
                                        .as_ref()
                                        .is_some_and(|(key, _)| key == &leave_line)
                                    {
                                        view.hovered_link = None;
                                        cx.notify();
                                    }
                                });
                            }
                        })
                        .on_click(move |event, _, cx| {
                            let ClickEvent::Mouse(click) = event else {
                                return;
                            };
                            let (Ok(down), Ok(up)) = (
                                click_layout.index_for_position(click.down.position),
                                click_layout.index_for_position(click.up.position),
                            ) else {
                                return;
                            };
                            if let Some(link) = links
                                .iter()
                                .find(|link| link.range.contains(&down) && link.range.contains(&up))
                            {
                                cx.open_url(&link.url);
                            }
                        })
                        .into_any_element()
                };
                let body = selectable(body, layout, text, cx);
                base.child(body).into_any_element()
            }
        }
    }
}

/// Joins a row's text to the selection.
fn selectable(
    body: AnyElement,
    layout: gpui::TextLayout,
    text: SharedString,
    cx: &gpui::App,
) -> AnyElement {
    let Some(slot) = TextSlot::current(cx, 0) else {
        return body;
    };
    let map = SourceMap::identity(text.len(), 0);
    Selectable::new(body, layout, slot, TextKind::Code, text, map).into_any_element()
}

/// Underlines `range` in `runs`, splitting runs at its edges.
fn underline_range(runs: Vec<TextRun>, range: std::ops::Range<usize>) -> Vec<TextRun> {
    let mut out = Vec::with_capacity(runs.len() + 2);
    let mut start = 0;
    for run in runs {
        let end = start + run.len;
        let (from, to) = (range.start.max(start), range.end.min(end));
        if from >= to {
            out.push(run);
        } else {
            if from > start {
                out.push(TextRun {
                    len: from - start,
                    ..run.clone()
                });
            }
            let mut linked = run.clone();
            linked.len = to - from;
            linked.underline = Some(UnderlineStyle {
                thickness: px(1.),
                color: None,
                wavy: false,
            });
            out.push(linked);
            if end > to {
                out.push(TextRun {
                    len: end - to,
                    ..run
                });
            }
        }
        start = end;
    }
    out
}

/// The colour of a line without ANSI colours: stderr and errors are red,
/// warnings amber.
fn tone(line: &LogLine, c: &nerve_ui::theme::Colors) -> Option<gpui::Hsla> {
    if line.is_error() {
        Some(c.destructive.fg)
    } else if line.level == Some(LogLevel::Warn) {
        Some(c.warning.fg)
    } else {
        None
    }
}

impl Render for LogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        self.sync_rows(cx);
        self.keep_seeking_start(cx);
        let row_height = ROW_HEIGHT * window.rem_size();
        if std::mem::take(&mut self.estimate) {
            let _ = self.list.clone().with_uniform_item_height(row_height);
        }
        let at_end = self.list.is_following_tail();
        self.logs.update(cx, |logs, cx| logs.hold(!at_end, cx));
        self.load_earlier_if_near_top(cx);
        // The last line rests as far above the toolbar as above the pane's edge.
        let rem = window.rem_size();
        self.scroll
            .settle(floating_toolbar_height(rem) + FLOATING_INSET.to_pixels(rem));
        self.prepare_selection(window);
        let full_width = (!self.wrap).then(|| self.full_width(window, cx));
        let c = cx.theme().colors.clone();

        let view = cx.entity().downgrade();
        let pointer_view = cx.weak_entity();
        let pointer: PointerHandler = Rc::new(move |event, _, cx| {
            pointer_view
                .update(cx, |this, cx| this.pointer(event, cx))
                .unwrap_or(false)
        });
        let rows = list(
            self.list.clone(),
            cx.processor(move |this, ix: usize, _, cx| {
                // Texts built while the row renders join the selection.
                let host = this.select.host.clone();
                set_current_row(cx, Some(RowScope { host, row: ix }));
                let element = this.row(ix, &view, cx);
                set_current_row(cx, None);
                element
            }),
        )
        .size_full();
        let content = match full_width {
            None => rows.into_any_element(),
            Some(width) => div()
                .id("log-side-scroll")
                .size_full()
                .overflow_x_scroll()
                // Otherwise a vertical wheel scrolls sideways too.
                .restrict_scroll_to_axis()
                .track_scroll(&self.side_scroll)
                .child(div().h_full().min_w_full().w(width).child(rows))
                .into_any_element(),
        };
        let list = PointerLayer::new(content, pointer).host(self.select.host.clone());
        let side_scroll = (!self.wrap).then(|| self.side_scroll.clone());
        let viewport = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(
                div()
                    .relative()
                    .top(-self.scroll.beyond())
                    .size_full()
                    .child(list),
            )
            // Over the list, so it takes the wheel first.
            .child(self.scroll.wheel_layer(side_scroll));

        let bounds = self.bounds.clone();
        let (state, list_width) = (self.list.clone(), self.list_width.clone());
        let laid_out = cx.weak_entity();
        div()
            .on_children_prepainted(move |children, window, cx| {
                if let Some(first) = children.first() {
                    bounds.set(*first);
                }
                // A new width drops the heights of the rows out of view. The
                // scrollbar needs an estimate until they are drawn again.
                let width = state.viewport_bounds().size.width;
                if list_width.replace(width) != width {
                    let _ = state.clone().with_uniform_item_height(row_height);
                }
                // The list notices only now that the reader reached the end.
                // The navigation was drawn before this layout, too.
                let moved = laid_out.upgrade().is_some_and(|view| {
                    let view = view.read(cx);
                    view.shown_place
                        .get()
                        .is_some_and(|shown| shown != view.place(cx))
                });
                if moved || state.is_following_tail() != at_end {
                    let view = laid_out.clone();
                    window.on_next_frame(move |_, cx| {
                        view.update(cx, |_, cx| cx.notify()).ok();
                    });
                }
            })
            .id(self.id.clone())
            .role(gpui::Role::Log)
            .aria_label("Output")
            .relative()
            .size_full()
            .min_h_0()
            .bg(c.surface.well)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if crate::views::transcript::is_menu_key(&event.keystroke) {
                    let at = this.bounds.get().origin + point(px(24.), px(24.));
                    this.open_menu_at(at, menu::Target::Background, window, cx);
                    cx.stop_propagation();
                } else if this.select_key(&event.keystroke, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_menu_gesture(cx.listener(|this, at: &Point<Pixels>, window, cx| {
                let target = menu::target_at(this, *at, cx);
                this.open_menu_at(*at, target, window, cx);
                cx.stop_propagation();
            }))
            .child(viewport)
            .vertical_scrollbar(
                SharedString::from(format!("{}-scrollbar", self.id)),
                &self.scroll,
            )
            .when(!self.wrap, |el| {
                el.horizontal_scrollbar(
                    SharedString::from(format!("{}-side-scrollbar", self.id)),
                    &self.side_scroll,
                )
            })
            .children(self.menu_overlay(cx))
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
