//! The PDF view's text: loading page text for the pages on screen, the
//! selection (pointer, copy, select all), the context menu and find (the
//! panel, the background scan over every page, highlights and stepping).

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, Hsla, Pixels, Point, SharedString,
    Subscription, Task, Window, anchored, deferred, div, point, px,
};
use nerve_ui::components::{ContextMenu, MenuEntry};
use nerve_ui::prelude::*;
use nerve_ui::search::{self, MAX_MATCHES, SearchOptions};
use nerve_ui::selection::{Pointer, Unit};

use super::find::{self, Match};
use super::select::{self, Resolve, TextPos};
use super::text::Rect;
use super::text_store::TextStore;
use super::view::PdfView;
use super::zoom::PX_PER_POINT;

/// Page texts loading at once for the pages on screen.
const MAX_TEXT_IN_FLIGHT: usize = 2;
/// How long one background step of the find scan runs before reporting.
const SCAN_SLICE: Duration = Duration::from_millis(30);

pub(super) struct FindState {
    pub open: bool,
    pub input: Entity<TextArea>,
    pub options: SearchOptions,
    pub error: Option<String>,
    pub matches: Vec<Match>,
    pub current: Option<usize>,
    /// Pages scanned so far.
    pub scanned: usize,
    /// The page the scan's first shown match is looked for from.
    pub from_page: usize,
    /// The running scan; replacing it cancels the old one.
    pub task: Task<()>,
}

impl FindState {
    pub fn new(cx: &mut Context<PdfView>) -> (Self, Subscription) {
        let input = cx.new(|cx| TextArea::new(cx).single_line(true).placeholder("Find"));
        let subscription = cx.subscribe(&input, |this, _, event: &TextAreaEvent, cx| match event {
            TextAreaEvent::Changed => this.search(cx),
            TextAreaEvent::Submit => this.step_match(true, cx),
            TextAreaEvent::SubmitBackward => this.step_match(false, cx),
            _ => {}
        });
        (
            Self {
                open: false,
                input,
                options: SearchOptions::default(),
                error: None,
                matches: Vec::new(),
                current: None,
                scanned: 0,
                from_page: 0,
                task: Task::ready(()),
            },
            subscription,
        )
    }

    fn reset(&mut self) {
        self.task = Task::ready(());
        self.matches.clear();
        self.current = None;
        self.scanned = 0;
        self.error = None;
    }
}

fn shortcut(key: &str) -> SharedString {
    if cfg!(target_os = "macos") {
        format!("⌘{key}").into()
    } else {
        format!("Ctrl+{key}").into()
    }
}

impl Resolve for PdfView {
    fn hit(&self, at: Point<Pixels>) -> Option<(TextPos, bool)> {
        let store = self.texts.as_ref()?;
        let (x, y) = self.content_point(at);
        let page = self.nearest_page(y)?;
        let (left, top, scale) = self.page_origin(page);
        let local = ((x - left) / scale, (y - top) / scale);
        let (width, height) = self.page_px(page);
        let on_page = x >= left && x <= left + width && y >= top && y <= top + height;
        let (index, on_text) = select::hit_page(&*store.cached(page)?, local)?;
        Some((TextPos::new(page, index), on_text && on_page))
    }

    fn unit(&self, pos: TextPos, unit: Unit) -> Range<TextPos> {
        let Some(text) = self.texts.as_ref().and_then(|s| s.cached(pos.page)) else {
            return pos..pos;
        };
        let range = select::unit_at(&text, pos.index, unit);
        TextPos::new(pos.page, range.start)..TextPos::new(pos.page, range.end)
    }
}

impl PdfView {
    // ---- Geometry ------------------------------------------------------

    /// A window point in content pixels (the scrolled surface's space).
    fn content_point(&self, at: Point<Pixels>) -> (f32, f32) {
        let origin = self.scroll.bounds().origin;
        let offset = self.scroll.offset();
        (
            (at.x - origin.x - offset.x).as_f32(),
            (at.y - origin.y - offset.y).as_f32(),
        )
    }

    /// The page under content height `y`, or the closer one across a gap.
    fn nearest_page(&self, y: f32) -> Option<usize> {
        if self.tops.is_empty() {
            return None;
        }
        let (page, _) = self.page_at(y);
        let bottom = self.tops[page] + self.page_px(page).1;
        if y > bottom && page + 1 < self.tops.len() && self.tops[page + 1] - y < y - bottom {
            return Some(page + 1);
        }
        Some(page)
    }

    /// The page's top-left corner in content pixels and pixels per point.
    pub(super) fn page_origin(&self, page: usize) -> (f32, f32, f32) {
        let width = self.page_px(page).0;
        let left = ((self.content_width() - width) / 2.0).max(0.0);
        (left, self.tops[page], PX_PER_POINT * self.zoom)
    }

    // ---- Page text -----------------------------------------------------

    /// Loads the text of `pages` that isn't cached yet, a few at a time.
    pub(super) fn load_text(&mut self, pages: Range<usize>, cx: &mut Context<Self>) {
        let Some(store) = self.texts.clone() else {
            return;
        };
        for page in pages {
            if self.text_in_flight.len() >= MAX_TEXT_IN_FLIGHT {
                break;
            }
            if self.text_in_flight.contains(&page) || store.cached(page).is_some() {
                continue;
            }
            self.text_in_flight.insert(page);
            let store = store.clone();
            cx.spawn(async move |this, cx| {
                cx.background_spawn(async move { store.load(page) }).await;
                this.update(cx, |this, cx| {
                    this.text_in_flight.remove(&page);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// Whether the page's text is loaded and has characters (an I-beam
    /// over it, nothing to select otherwise).
    pub(super) fn has_text(&self, page: usize) -> bool {
        self.texts
            .as_ref()
            .and_then(|s| s.cached(page))
            .is_some_and(|t| !t.is_empty())
    }

    // ---- Selection -----------------------------------------------------

    pub(super) fn on_pointer(
        &mut self,
        pointer: Pointer,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.texts.is_none() {
            return false;
        }
        if matches!(pointer, Pointer::Down { .. }) {
            self.menu = None;
        }
        let mut select = std::mem::take(&mut self.select);
        let outcome = select.pointer(pointer, &*self);
        self.select = select;
        if outcome.changed {
            cx.notify();
        }
        outcome.consumed
    }

    /// Per frame, while dragging: follow the pointer and scroll at an edge.
    pub(super) fn prepare_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.select.is_dragging() {
            return;
        }
        let mut select = std::mem::take(&mut self.select);
        select.prepare(&self.scroll, &*self, window);
        self.select = select;
        cx.notify();
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        self.select.select_all(self.sizes().len());
        cx.notify();
    }

    pub(super) fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if self.select.clear() {
            cx.notify();
        }
    }

    /// Copies the selection as plain text; pages off screen load their text
    /// in the background first.
    pub(super) fn copy(&mut self, cx: &mut Context<Self>) {
        let (Some(range), Some(store)) = (self.select.range(), self.texts.clone()) else {
            return;
        };
        cx.spawn(async move |_, cx| {
            let text = cx
                .background_spawn(async move { select::selected_text(&range, |p| store.load(p)) })
                .await;
            if !text.is_empty() {
                cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text)));
            }
        })
        .detach();
    }

    /// The selection within one page when it is short and on one line, to
    /// seed find with.
    fn selected_phrase(&self) -> Option<String> {
        let range = self.select.range()?;
        if range.start.page != range.end.page {
            return None;
        }
        let text = self.texts.as_ref()?.cached(range.start.page)?;
        let local = select::page_range(&range, range.start.page, text.chars.len())?;
        let phrase = text.slice(local).trim();
        (!phrase.is_empty() && phrase.len() <= 200 && !phrase.contains('\n'))
            .then(|| phrase.to_string())
    }

    // ---- Find ----------------------------------------------------------

    pub(super) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.texts.is_none() {
            return;
        }
        self.goto_open = false;
        let seed = self.selected_phrase();
        let was_open = std::mem::replace(&mut self.find.open, true);
        self.find.input.update(cx, |input, cx| {
            if let Some(seed) = &seed {
                input.set_text(seed.clone(), cx);
            }
            input.select_all_text(cx);
        });
        // Closing dropped the matches; a changed seed searches again through
        // the field's change event, which restarts this scan.
        if !was_open {
            self.search(cx);
        }
        let focus = self.find.input.read(cx).focus_handle_ref().clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
        cx.notify();
    }

    /// Closes find and drops its highlights; the selection stays.
    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find.open {
            return;
        }
        self.find.open = false;
        self.find.reset();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn toggle_option(&mut self, set: fn(&mut SearchOptions), cx: &mut Context<Self>) {
        set(&mut self.find.options);
        self.search(cx);
    }

    /// Starts a scan of every page for the field's query, replacing any
    /// running one.
    pub(super) fn search(&mut self, cx: &mut Context<Self>) {
        self.find.reset();
        cx.notify();
        let query = self.find.input.read(cx).text().to_string();
        let Some(store) = self.texts.clone() else {
            return;
        };
        if query.is_empty() || !self.find.open {
            return;
        }
        let re = match search::compile(&query, self.find.options) {
            Ok(re) => re,
            Err(error) => {
                self.find.error = Some(error);
                return;
            }
        };
        self.find.from_page = self.current;
        let count = store.page_count();
        self.find.task = cx.spawn(async move |this, cx| {
            let (mut page, mut total) = (0, 0);
            while page < count && total < MAX_MATCHES {
                let (store, re) = (store.clone(), re.clone());
                let limit = MAX_MATCHES - total;
                let (next, found) = cx
                    .background_spawn(async move {
                        let started = Instant::now();
                        let (mut next, mut found) = (page, Vec::new());
                        while next < count && found.len() < limit && started.elapsed() < SCAN_SLICE
                        {
                            let text = store.load(next);
                            found.extend(find::page_matches(next, &text, &re, limit - found.len()));
                            next += 1;
                        }
                        (next, found)
                    })
                    .await;
                total += found.len();
                let next = if total >= MAX_MATCHES { count } else { next };
                if this
                    .update(cx, |this, cx| this.scanned(next, found, cx))
                    .is_err()
                {
                    return;
                }
                page = next;
            }
        });
    }

    fn scanned(&mut self, next: usize, found: Vec<Match>, cx: &mut Context<Self>) {
        self.find.matches.extend(found);
        self.find.scanned = next;
        let done = next >= self.sizes().len();
        if self.find.current.is_none() && !self.find.matches.is_empty() {
            let from = self.find.from_page;
            let at = self.find.matches.partition_point(|m| m.page < from);
            if at < self.find.matches.len() {
                self.show_match(at, cx);
            } else if done {
                self.show_match(0, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn step_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(next) = find::step(&self.find.matches, self.find.current, forward, self.current)
        {
            self.show_match(next, cx);
        }
    }

    /// F3 / Shift+F3: steps, or opens find when it is closed.
    pub(super) fn find_again(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.find.open {
            self.step_match(forward, cx);
        } else {
            self.open_find(window, cx);
        }
    }

    /// Makes match `ix` current and scrolls it into view: centred when it
    /// is off screen or clipped, left alone when fully visible.
    fn show_match(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.find.current = Some(ix);
        let Some(m) = self.find.matches.get(ix) else {
            return;
        };
        let Some(r) = m.rects.iter().copied().reduce(Rect::union) else {
            return;
        };
        let (left, top, scale) = self.page_origin(m.page);
        let (x0, x1) = (left + r.x0 * scale, left + r.x1 * scale);
        let (y0, y1) = (top + r.y0 * scale, top + r.y1 * scale);
        let (vw, vh) = (self.viewport.width.as_f32(), self.viewport.height.as_f32());
        let sy = self.scroll_y();
        if y0 < sy || y1 > sy + vh {
            self.scroll_to_y((y0 + y1) / 2.0 - vh / 2.0);
        }
        let sx = -self.scroll.offset().x.as_f32();
        if x0 < sx || x1 > sx + vw {
            let (max_x, _) = self.max_scroll();
            let x = ((x0 + x1) / 2.0 - vw / 2.0).clamp(0.0, max_x);
            self.scroll
                .set_offset(point(px(-x), self.scroll.offset().y));
        }
        cx.notify();
    }

    /// Highlights to paint over `page`, in page points: find matches (the
    /// current one stronger), then the selection.
    pub(super) fn highlights(&self, page: usize, cx: &App) -> Vec<(Rect, Hsla)> {
        let c = &cx.theme().colors;
        let mut out = Vec::new();
        let matches = &self.find.matches;
        let start = matches.partition_point(|m| m.page < page);
        let end = matches.partition_point(|m| m.page <= page);
        for (ix, m) in matches[start..end].iter().enumerate() {
            let current = self.find.current == Some(start + ix);
            let tint = c.warning.fg.opacity(if current { 0.7 } else { 0.35 });
            out.extend(m.rects.iter().map(|r| (*r, tint)));
        }
        if let Some(range) = self.select.range()
            && let Some(text) = self.texts.as_ref().and_then(|s| s.cached(page))
            && let Some(local) = select::page_range(&range, page, text.chars.len())
        {
            out.extend(
                select::range_rects(&text, local)
                    .into_iter()
                    .map(|r| (r, c.text_selection)),
            );
        }
        out
    }

    // ---- Chrome --------------------------------------------------------

    pub(super) fn find_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        FloatingToolbar::new("pdf-find-bar", "Find").group(
            FloatingToolbarGroup::new().child(
                FloatingToolbarButton::new("pdf-find", "Find")
                    .icon(IconName::Search)
                    .shortcut(shortcut("F"))
                    .pressed(self.find.open)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.find.open {
                            this.close_find(window, cx);
                        } else {
                            this.open_find(window, cx);
                        }
                    })),
            ),
        )
    }

    pub(super) fn find_panel(&self, cx: &mut Context<Self>) -> FloatingPanel {
        let has_query = !self.find.input.read(cx).is_empty();
        let error = self.find.error.clone();
        let readout = find::readout(
            has_query,
            error.is_some(),
            self.find.matches.len(),
            self.find.current,
            self.find.scanned,
            self.sizes().len(),
        );
        let options = self.find.options;
        let readout = FloatingToolbarText::new(readout);
        FloatingPanel::new("pdf-find-panel", "Find in PDF")
            .size(FloatingPanelSize::Large)
            .child(
                div()
                    .h_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(TextInput::new(&self.find.input).error(error.clone())),
                    )
                    .child(if error.is_some() {
                        readout.destructive()
                    } else {
                        readout
                    })
                    .child(
                        FloatingToolbarButton::new("pdf-find-case", "Match case")
                            .text("Aa")
                            .pressed(options.match_case)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_option(|o| o.match_case = !o.match_case, cx)
                            })),
                    )
                    .child(
                        FloatingToolbarButton::new("pdf-find-word", "Whole word")
                            .text("W")
                            .pressed(options.whole_word)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_option(|o| o.whole_word = !o.whole_word, cx)
                            })),
                    )
                    .child(
                        FloatingToolbarButton::new("pdf-find-regex", "Regular expression")
                            .text(".*")
                            .pressed(options.regex)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_option(|o| o.regex = !o.regex, cx)
                            })),
                    )
                    .child(
                        FloatingToolbarButton::new("pdf-find-prev", "Previous match")
                            .icon(IconName::ArrowUp)
                            .shortcut("Shift+Enter")
                            .on_click(cx.listener(|this, _, _, cx| this.step_match(false, cx))),
                    )
                    .child(
                        FloatingToolbarButton::new("pdf-find-next", "Next match")
                            .icon(IconName::ArrowDown)
                            .shortcut("Enter")
                            .on_click(cx.listener(|this, _, _, cx| this.step_match(true, cx))),
                    )
                    .child(
                        FloatingToolbarButton::new("pdf-find-close", "Close")
                            .icon(IconName::X)
                            .shortcut("Esc")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_find(window, cx)),
                            ),
                    ),
            )
    }

    pub(super) fn context_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let position = self.menu?;
        let view = cx.entity();
        let has_selection = self.select.range().is_some();
        let entries = vec![
            MenuEntry::item("Copy", {
                let view = view.clone();
                move |_, cx| view.update(cx, |this, cx| this.copy(cx))
            })
            .icon(IconName::Copy)
            .shortcut(shortcut("C"))
            .disabled(!has_selection),
            MenuEntry::item("Select all", {
                let view = view.clone();
                move |_, cx| view.update(cx, |this, cx| this.select_all(cx))
            })
            .shortcut(shortcut("A")),
            MenuEntry::Separator,
            MenuEntry::item("Find…", {
                let view = view.clone();
                move |window, cx| view.update(cx, |this, cx| this.open_find(window, cx))
            })
            .icon(IconName::Search)
            .shortcut(shortcut("F")),
        ];
        let (out, dismiss) = (view.clone(), view);
        Some(
            deferred(
                anchored().position(position).snap_to_window().child(
                    div()
                        .on_mouse_down_out(move |_, _, cx| {
                            out.update(cx, |this, cx| {
                                this.menu = None;
                                cx.notify();
                            })
                        })
                        .child(ContextMenu::new("pdf-context", entries).on_dismiss(
                            move |_, cx| {
                                dismiss.update(cx, |this, cx| {
                                    this.menu = None;
                                    cx.notify();
                                })
                            },
                        )),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

/// Builds the text store once the document is open.
pub(super) fn store_for(engine: &super::engine::SharedEngine) -> Arc<TextStore> {
    TextStore::new(engine.clone(), super::text_store::TEXT_BUDGET)
}
