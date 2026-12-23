//! `LogView`: a terminal-style view of a [`LogWindow`], after the web's
//! `LogView` (`ui-kit/…/log-view/log-view.svelte`). A `uniform_list` of
//! one-line rows (lines are clipped, not wrapped: the list needs one row
//! height) with ANSI colours from the transcript's output parser, clickable
//! HTTP(S) links, the shared scrollbar, and the web's follow rules:
//!
//! - it follows new output while the reader is at the end;
//! - a wheel scroll up (or dragging the scrollbar away) stops following,
//!   reaching the end again resumes it;
//! - near the top it loads earlier output, keeping the reader's place;
//! - a floating button jumps to the latest output;
//! - drag-select spans lines (double-click a word, triple-click a line), and
//!   Copy copies the visible text; right-click copies the selection, line,
//!   command or loaded output, or opens a link under the pointer.
//!
//! The view does not own the window: the host creates it (and chooses when
//! it is active), so a command's output tab can reuse the view with another
//! [`LogSource`].

mod menu;
mod rows;
mod select;
mod window;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, ElementId, Entity, FocusHandle, InteractiveElement,
    InteractiveText, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Pixels,
    Render, ScrollEvent, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled,
    StyledText, Subscription, TextRun, UnderlineStyle, UniformListScrollHandle, WeakEntity, Window,
    div, point, px, rems, uniform_list,
};
use nerve_ui::components::log_window::{LogLevel, LogLine};
use nerve_ui::components::{
    Button, ButtonStyle, FloatingLayer, FloatingNotice, FloatingToolbar, FloatingToolbarButton,
    FloatingToolbarGroup, ScrollbarExt,
};
use nerve_ui::prelude::*;
use nerve_ui::selection::{
    PointerHandler, PointerLayer, RowScope, Selectable, SourceMap, TextKind, TextSlot,
    set_current_row,
};

pub use self::rows::{Row, RowMap};
pub use self::window::{LogEvent, LogFuture, LogSource, LogWindow};
use super::transcript::{find_urls, terminal_line};

/// Terminal rows (`--terminal-line-height`, as tool output).
const ROW_HEIGHT: gpui::Rems = rems(1.0625);
/// How close to the end counts as being at the end.
const END_THRESHOLD: Pixels = px(24.);
/// Within this distance of the top, earlier output loads.
const TOP_THRESHOLD: Pixels = px(48.);

pub struct LogView {
    id: SharedString,
    logs: Entity<LogWindow>,
    /// Shown above the first line once the start of the output is loaded.
    command: Option<SharedString>,
    empty_label: SharedString,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    /// Text selection across lines (`select.rs`).
    select: select::SelectState,
    /// The context menu (`menu.rs`).
    menu: menu::MenuState,
    /// The log list's bounds, to anchor the keyboard-opened menu.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The reader's intent to follow new output. Only a user scroll away from
    /// the end clears it.
    pinned: bool,
    /// The link under the pointer: its line key and index in that line's
    /// links. Only that URL is underlined while the pointer is over it.
    hovered_link: Option<(String, usize)>,
    seen_revision: u64,
    _events: Subscription,
}

impl LogView {
    pub fn new(
        id: impl Into<SharedString>,
        logs: Entity<LogWindow>,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = cx.subscribe(&logs, |this, _, event: &LogEvent, cx| {
            if let LogEvent::Prepended { added } = *event
                && !this.pinned
            {
                let start = this.row_map(cx).line_start();
                this.scroll
                    .scroll_to_item_strict(start + added, ScrollStrategy::Top);
            }
            this.hovered_link = None;
            cx.notify();
        });
        cx.observe(&logs, |_, _, cx| cx.notify()).detach();
        Self {
            id: id.into(),
            logs,
            command: None,
            empty_label: "No output yet.".into(),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
            select: select::SelectState::new(),
            menu: menu::MenuState::new(cx),
            bounds: Rc::new(Cell::new(Bounds::default())),
            pinned: true,
            hovered_link: None,
            seen_revision: 0,
            _events: events,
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

    fn jump_to_latest(&mut self, cx: &mut Context<Self>) {
        self.pinned = true;
        self.logs.update(cx, |logs, cx| logs.jump_to_latest(cx));
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    /// Distance of the viewport's end from the content's end.
    fn distance_from_end(&self) -> Pixels {
        let state = self.scroll.0.borrow();
        let max = state.base_handle.max_offset().y;
        let offset = -state.base_handle.offset().y;
        (max - offset).max(px(0.))
    }

    /// Re-reads the scroll position: reaching the end resumes following, a
    /// scroll away that no wheel reported (the scrollbar) stops it.
    fn track_scroll(&mut self, cx: &mut Context<Self>) {
        let revision = self.logs.read(cx).revision();
        let (laid_out, pending_scroll, max) = {
            let state = self.scroll.0.borrow();
            (
                state.last_item_size.is_some(),
                state.deferred_scroll_to_item.is_some(),
                state.base_handle.max_offset().y,
            )
        };
        if revision != self.seen_revision {
            self.seen_revision = revision;
            if self.pinned && self.logs.read(cx).state().following {
                self.scroll.scroll_to_bottom();
            }
        } else if laid_out && !pending_scroll {
            let at_end = max <= px(0.) || self.distance_from_end() <= END_THRESHOLD;
            if at_end {
                self.pinned = true;
            } else if self.pinned && self.logs.read(cx).state().following {
                self.pinned = false;
            }
        }
        let pinned = self.pinned;
        self.logs.update(cx, |logs, cx| logs.hold(!pinned, cx));
    }

    /// Loads earlier output while the reader is near the top, or the lines
    /// do not fill the viewport.
    fn load_earlier_if_near_top(&mut self, cx: &mut Context<Self>) {
        let (laid_out, max, offset) = {
            let state = self.scroll.0.borrow();
            (
                state.last_item_size.is_some(),
                state.base_handle.max_offset().y,
                -state.base_handle.offset().y,
            )
        };
        let logs = self.logs.read(cx);
        let can_load = laid_out
            && logs.state().has_more_before()
            && logs.earlier_error().is_none()
            && !logs.loading_earlier()
            && !logs.loading();
        if can_load && (max <= TOP_THRESHOLD || offset <= TOP_THRESHOLD) {
            let logs = self.logs.clone();
            cx.defer(move |cx| logs.update(cx, |logs, cx| logs.load_earlier(cx)));
        }
    }

    fn row(&self, row: Row, view: &WeakEntity<Self>, cx: &mut gpui::App) -> AnyElement {
        let c = cx.theme().colors.clone();
        let base = div()
            .h(ROW_HEIGHT)
            .w_full()
            .px_3()
            .overflow_hidden()
            .whitespace_nowrap();
        match row {
            Row::Retention => base
                .text_color(c.text.muted)
                .font_family(nerve_ui::style::FONT_SANS)
                .child("Earlier output is no longer retained.")
                .into_any_element(),
            Row::Command => {
                let text = self.command.as_deref().unwrap_or_default().to_string();
                let menu_view = view.clone();
                base.text_color(c.text.default)
                    .child(format!("$ {text}"))
                    .on_mouse_down(
                        MouseButton::Right,
                        move |event: &MouseDownEvent, window, cx| {
                            let text = text.clone();
                            menu_view
                                .update(cx, |this, cx| {
                                    this.open_menu_at(
                                        event.position,
                                        menu::Target::Command { text },
                                        window,
                                        cx,
                                    )
                                })
                                .ok();
                            cx.stop_propagation();
                        },
                    )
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
                let body = match TextSlot::current(cx, 0) {
                    Some(slot) => Selectable::new(
                        body,
                        layout,
                        slot,
                        TextKind::Code,
                        text.clone(),
                        SourceMap::identity(text.len(), 0),
                    )
                    .into_any_element(),
                    None => body,
                };
                base.child(body).into_any_element()
            }
        }
    }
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
        self.track_scroll(cx);
        self.load_earlier_if_near_top(cx);
        self.prepare_selection(window, cx);
        let c = cx.theme().colors.clone();
        let map = self.row_map(cx);
        let logs = self.logs.read(cx);
        let following = logs.state().following;
        let loading_earlier = logs.loading_earlier();
        let earlier_error = logs.earlier_error().map(str::to_string);
        let row_height = ROW_HEIGHT * window.rem_size();

        let view = cx.entity().downgrade();
        let pointer_view = cx.weak_entity();
        let pointer: PointerHandler = Rc::new(move |event, _, cx| {
            pointer_view
                .update(cx, |this, cx| this.pointer(event, cx))
                .unwrap_or(false)
        });
        let list = uniform_list(
            SharedString::from(format!("{}-rows", self.id)),
            map.count(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|ix| {
                        // Texts built while the row renders join the selection.
                        let host = this.select.host.clone();
                        set_current_row(cx, Some(RowScope { host, row: ix }));
                        let element = this.row(map.at(ix), &view, cx);
                        set_current_row(cx, None);
                        element
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full()
        .py_3()
        .text_role(TextRole::Code)
        .font_mono();
        let list = PointerLayer::new(list, pointer).host(self.select.host.clone());

        let mut layer = FloatingLayer::new();
        if loading_earlier {
            layer = layer.bottom_start(FloatingNotice::new(
                "log-earlier",
                "Loading earlier output…",
            ));
        }
        if let Some(message) = earlier_error {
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
        if !self.pinned || !following {
            let view = cx.entity();
            layer = layer.bottom_end(
                FloatingToolbar::new("log-nav", "Output navigation")
                    .vertical()
                    .group(
                        FloatingToolbarGroup::new().child(
                            FloatingToolbarButton::new("log-latest", "Jump to latest output")
                                .icon(IconName::ArrowDown)
                                .on_click(move |_, _, cx| {
                                    view.update(cx, |this, cx| this.jump_to_latest(cx))
                                }),
                        ),
                    ),
            );
        }

        let bounds = self.bounds.clone();
        div()
            .on_children_prepainted(move |children, _, _| {
                if let Some(first) = children.first() {
                    bounds.set(*first);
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
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    let target = menu::target_at(this, event.position, cx);
                    this.open_menu_at(event.position, target, window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                if event.delta.pixel_delta(row_height).y > px(0.) && this.pinned {
                    this.pinned = false;
                    cx.notify();
                }
            }))
            .child(list)
            .vertical_scrollbar(
                SharedString::from(format!("{}-scrollbar", self.id)),
                &self.scroll,
            )
            .child(layer)
            .children(self.menu_overlay(cx))
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
