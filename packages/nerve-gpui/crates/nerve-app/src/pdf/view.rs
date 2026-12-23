//! [`PdfView`]: pages of one PDF with floating chrome.
//!
//! Layout is exact: every page's size is known from the document, so the
//! view keeps the page tops itself and renders only the pages near the
//! viewport as absolutely placed children of one scrolling surface (a `list`
//! would have to measure pages to know the scroll extent).

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    Action, App, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable, ImageSource,
    IntoElement, KeyBinding, ObjectFit, ParentElement, Pixels, Point, Render, RenderImage,
    ScrollHandle, SharedString, Size, Styled, Task, Window, actions, canvas, div, fill, img, point,
    px, size,
};
use nerve_ui::NavKey;
use nerve_ui::prelude::*;
use nerve_ui::selection::{PointerHandler, PointerLayer};

use super::cache::{DEFAULT_BUDGET, Key, PageCache};
use super::engine::{OpenError, PageSize, SharedEngine};
use super::hayro_engine;
use super::password::{KeyOutcome, PasswordField};
use super::select::PdfSelect;
use super::text_store::TextStore;
use super::view_text::{self, FindState};
use super::zoom::{self, PX_PER_POINT, ZoomMode};

actions!(
    pdf_view,
    [
        PageUp,
        PageDown,
        LineUp,
        LineDown,
        FirstPage,
        LastPage,
        ZoomIn,
        ZoomOut,
        ZoomActual,
        ZoomFitWidth,
        ZoomFitPage,
        GoToPage,
        Escape,
        Copy,
        SelectAll,
        Find,
        FindNext,
        FindPrevious,
    ]
);

const CONTEXT: &str = "PdfView";
/// Space around the pages.
const MARGIN: f32 = 16.0;
/// Space between pages.
const GAP: f32 = 12.0;
/// Pages in flight on the background executor.
const MAX_IN_FLIGHT: usize = 2;
/// Scroll step of the arrow keys, in pixels.
const LINE: f32 = 48.0;

pub fn bind_keys(cx: &mut App) {
    let ctx = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("pageup", PageUp, ctx),
        KeyBinding::new("pagedown", PageDown, ctx),
        KeyBinding::new("up", LineUp, ctx),
        KeyBinding::new("down", LineDown, ctx),
        KeyBinding::new("home", FirstPage, ctx),
        KeyBinding::new("end", LastPage, ctx),
        KeyBinding::new(nerve_ui::secondary!("="), ZoomIn, ctx),
        KeyBinding::new(nerve_ui::secondary!("+"), ZoomIn, ctx),
        KeyBinding::new(nerve_ui::secondary!("-"), ZoomOut, ctx),
        KeyBinding::new(nerve_ui::secondary!("0"), ZoomActual, ctx),
        KeyBinding::new(nerve_ui::secondary!("g"), GoToPage, ctx),
        KeyBinding::new("escape", Escape, ctx),
        KeyBinding::new(nerve_ui::secondary!("c"), Copy, ctx),
        KeyBinding::new(nerve_ui::secondary!("a"), SelectAll, ctx),
        KeyBinding::new(nerve_ui::secondary!("f"), Find, ctx),
        KeyBinding::new("f3", FindNext, ctx),
        KeyBinding::new("shift-f3", FindPrevious, ctx),
    ]);
}

enum State {
    Opening,
    Password { wrong: bool, busy: bool },
    Ready,
    Failed(String),
}

/// What the view reports to its host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfEvent {
    /// The file can't be shown (the reason); the host adds Open in default app and Copy path.
    Failed(String),
}

impl EventEmitter<PdfEvent> for PdfView {}

pub struct PdfView {
    name: SharedString,
    bytes: Arc<[u8]>,
    state: State,
    engine: Option<SharedEngine>,
    pub(super) focus: FocusHandle,
    pub(super) scroll: ScrollHandle,
    mode: ZoomMode,
    pub(super) zoom: f32,
    /// The scroll surface's size at the last layout.
    pub(super) viewport: Size<Pixels>,
    scale_factor: f32,
    /// Top of each page and the total height, in logical pixels.
    pub(super) tops: Vec<f32>,
    total_height: f32,
    widest: f32,
    largest_pt: (f32, f32),
    cache: PageCache<Arc<RenderImage>>,
    in_flight: HashSet<Key>,
    /// The page at the top of the view.
    pub(super) current: usize,
    pub(super) goto_open: bool,
    /// Page text, once the document is open.
    pub(super) texts: Option<Arc<TextStore>>,
    pub(super) text_in_flight: HashSet<usize>,
    pub(super) select: PdfSelect,
    pub(super) find: FindState,
    /// Where the context menu is open.
    pub(super) menu: Option<Point<Pixels>>,
    goto_input: Entity<TextArea>,
    password: PasswordField,
    focus_password: bool,
    fonts_notice: bool,
    _task: Task<()>,
    _subscriptions: Vec<gpui::Subscription>,
}

impl PdfView {
    /// A view of the PDF in `bytes`; `name` is the file's name (accessible
    /// label). Opening and rendering run in the background.
    pub fn new(bytes: Arc<[u8]>, name: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let goto_input = cx.new(|cx| {
            let mut input = TextArea::new(cx)
                .single_line(true)
                .placeholder("Page number");
            // Escape reaches the view as an event instead of dying in the field.
            input.set_intercept_navigation(true);
            input
        });
        let subscription =
            cx.subscribe(
                &goto_input,
                |this, _, event: &TextAreaEvent, cx| match event {
                    TextAreaEvent::Submit | TextAreaEvent::Navigate(NavKey::Enter) => {
                        this.submit_goto(cx)
                    }
                    TextAreaEvent::Navigate(NavKey::Escape) => this.escape_goto(cx),
                    _ => {}
                },
            );
        let (find, find_subscription) = FindState::new(cx);
        let mut this = Self {
            name: name.into(),
            bytes,
            state: State::Opening,
            engine: None,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            mode: ZoomMode::FitWidth,
            zoom: 1.0,
            viewport: size(px(0.), px(0.)),
            scale_factor: 1.0,
            tops: Vec::new(),
            total_height: 0.0,
            widest: 0.0,
            largest_pt: (612.0, 792.0),
            cache: PageCache::new(DEFAULT_BUDGET),
            in_flight: HashSet::new(),
            current: 0,
            goto_open: false,
            texts: None,
            text_in_flight: HashSet::new(),
            select: PdfSelect::default(),
            find,
            menu: None,
            goto_input,
            password: PasswordField::new(cx),
            focus_password: false,
            fonts_notice: false,
            _task: Task::ready(()),
            _subscriptions: vec![subscription, find_subscription],
        };
        this.open(None, cx);
        this
    }

    /// Sets the memory budget of the bitmap cache.
    #[allow(dead_code)]
    pub fn set_memory_budget(&mut self, bytes: usize) {
        self.cache = PageCache::new(bytes);
    }

    fn open(&mut self, password: Option<String>, cx: &mut Context<Self>) {
        if let State::Password { busy, .. } = &mut self.state {
            *busy = true;
        }
        let bytes = self.bytes.clone();
        self._task = cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { hayro_engine::open(bytes, password.as_deref()) })
                .await;
            this.update(cx, |this, cx| this.opened(result, cx)).ok();
        });
        cx.notify();
    }

    fn opened(&mut self, result: Result<SharedEngine, OpenError>, cx: &mut Context<Self>) {
        match result {
            Ok(engine) => {
                let sizes = engine.page_sizes();
                self.widest = sizes.iter().map(|s| s.width).fold(0.0, f32::max);
                self.largest_pt = (
                    self.widest,
                    sizes.iter().map(|s| s.height).fold(0.0, f32::max),
                );
                self.texts = Some(view_text::store_for(&engine));
                self.engine = Some(engine);
                self.state = State::Ready;
                self.relayout(None);
                self.focus_password = false;
            }
            Err(OpenError::PasswordRequired) => {
                self.state = State::Password {
                    wrong: false,
                    busy: false,
                };
                self.focus_password = true;
            }
            Err(OpenError::WrongPassword) => {
                self.state = State::Password {
                    wrong: true,
                    busy: false,
                };
                self.focus_password = true;
            }
            Err(OpenError::Unreadable(reason)) => {
                cx.emit(PdfEvent::Failed(reason.clone()));
                self.state = State::Failed(reason);
            }
        }
        cx.notify();
    }

    fn submit_password(&mut self, cx: &mut Context<Self>) {
        if self.password.is_empty() || matches!(self.state, State::Password { busy: true, .. }) {
            return;
        }
        let password = self.password.take();
        self.open(Some(password), cx);
    }

    // ---- Geometry ----------------------------------------------------

    pub(super) fn sizes(&self) -> &[PageSize] {
        self.engine.as_ref().map_or(&[], |e| e.page_sizes())
    }

    pub(super) fn page_px(&self, ix: usize) -> (f32, f32) {
        let size = self.sizes()[ix];
        (
            size.width * PX_PER_POINT * self.zoom,
            size.height * PX_PER_POINT * self.zoom,
        )
    }

    pub(super) fn content_width(&self) -> f32 {
        let pages = self.widest * PX_PER_POINT * self.zoom + 2.0 * MARGIN;
        pages.max(self.viewport.width.as_f32())
    }

    /// Recomputes the zoom (for the fit modes) and the page tops. `anchor`
    /// is a document point (page, fraction down the page) to keep at the
    /// middle of the viewport; `None` keeps the scroll position as it is.
    fn relayout(&mut self, anchor: Option<(usize, f32)>) {
        if self.engine.is_none() {
            return;
        }
        let viewport = (self.viewport.width.as_f32(), self.viewport.height.as_f32());
        if viewport.0 > 0.0 {
            self.zoom = zoom::resolve(self.mode, viewport, self.largest_pt, MARGIN);
        }
        let mut top = MARGIN;
        self.tops.clear();
        for ix in 0..self.sizes().len() {
            self.tops.push(top);
            top += self.page_px(ix).1 + GAP;
        }
        self.total_height = top - GAP + MARGIN;
        if let Some((page, fraction)) = anchor {
            let page = page.min(self.tops.len() - 1);
            let y = self.tops[page] + fraction * self.page_px(page).1 - viewport.1 / 2.0;
            self.scroll_to_y(y);
        } else {
            let y = -self.scroll.offset().y.as_f32();
            self.scroll_to_y(y);
        }
    }

    pub(super) fn max_scroll(&self) -> (f32, f32) {
        (
            (self.content_width() - self.viewport.width.as_f32()).max(0.0),
            (self.total_height - self.viewport.height.as_f32()).max(0.0),
        )
    }

    pub(super) fn scroll_to_y(&self, y: f32) {
        let (max_x, max_y) = self.max_scroll();
        let x = (-self.scroll.offset().x.as_f32()).clamp(0.0, max_x);
        self.scroll.set_offset(Point {
            x: px(-x),
            y: px(-y.clamp(0.0, max_y)),
        });
    }

    pub(super) fn scroll_y(&self) -> f32 {
        -self.scroll.offset().y.as_f32()
    }

    /// The page at `y` (document pixels) and how far down it `y` is.
    pub(super) fn page_at(&self, y: f32) -> (usize, f32) {
        if self.tops.is_empty() {
            return (0, 0.0);
        }
        let ix = self.tops.partition_point(|top| *top <= y).saturating_sub(1);
        let height = self.page_px(ix).1.max(1.0);
        (ix, ((y - self.tops[ix]) / height).clamp(0.0, 1.0))
    }

    /// The pages overlapping `[from, to)`.
    fn pages_between(&self, from: f32, to: f32) -> std::ops::Range<usize> {
        if self.tops.is_empty() {
            return 0..0;
        }
        let start = self.page_at(from).0;
        let end = self.tops.partition_point(|top| *top < to);
        start..end.max(start + 1).min(self.tops.len())
    }

    // ---- Zoom and navigation ----------------------------------------

    pub(super) fn set_mode(&mut self, mode: ZoomMode, cx: &mut Context<Self>) {
        if self.engine.is_none() {
            return;
        }
        let centre = self.scroll_y() + self.viewport.height.as_f32() / 2.0;
        let horizontal = self.horizontal_centre();
        self.mode = mode;
        let anchor = self.page_at(centre);
        self.relayout(Some(anchor));
        self.restore_horizontal(horizontal);
        cx.notify();
    }

    fn horizontal_centre(&self) -> f32 {
        let width = self.content_width().max(1.0);
        (-self.scroll.offset().x.as_f32() + self.viewport.width.as_f32() / 2.0) / width
    }

    fn restore_horizontal(&self, fraction: f32) {
        let x = fraction * self.content_width() - self.viewport.width.as_f32() / 2.0;
        let (max_x, _) = self.max_scroll();
        self.scroll.set_offset(Point {
            x: px(-x.clamp(0.0, max_x)),
            y: self.scroll.offset().y,
        });
    }

    /// Zooms by `factor` keeping the document point under `pointer` (window
    /// coordinates) where it is.
    fn zoom_at(&mut self, factor: f32, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        if self.engine.is_none() {
            return;
        }
        let next = (self.zoom * factor).clamp(zoom::MIN_ZOOM, zoom::MAX_ZOOM);
        if (next - self.zoom).abs() < f32::EPSILON {
            return;
        }
        let origin = self.scroll.bounds().origin;
        let (px_, py) = (
            (pointer.x - origin.x).as_f32(),
            (pointer.y - origin.y).as_f32(),
        );
        let (page, fraction) = self.page_at(self.scroll_y() + py);
        let across = (-self.scroll.offset().x.as_f32() + px_) / self.content_width().max(1.0);
        self.mode = ZoomMode::Custom(next);
        self.relayout(Some((page, fraction)));
        let y = self.tops[page] + fraction * self.page_px(page).1 - py;
        self.scroll_to_y(y);
        let (max_x, _) = self.max_scroll();
        let x = (across * self.content_width() - px_).clamp(0.0, max_x);
        self.scroll.set_offset(Point {
            x: px(-x),
            y: self.scroll.offset().y,
        });
        cx.notify();
    }

    fn zoom_by(&mut self, up: bool, cx: &mut Context<Self>) {
        let next = zoom::step(self.zoom, up);
        self.set_mode(ZoomMode::Custom(next), cx);
    }

    /// Pages in view that have no bitmap at any resolution yet (shown as
    /// blank paper). A scroll-smoothness probe for the dev preview.
    pub fn blank_pages_in_view(&self) -> usize {
        let top = self.scroll_y();
        let bucket = zoom::bucket_for(self.zoom);
        self.pages_between(top, top + self.viewport.height.as_f32())
            .filter(|page| self.cache.best_for(*page, bucket).is_none())
            .count()
    }

    pub fn scroll_by(&mut self, dy: f32, cx: &mut Context<Self>) {
        self.scroll_to_y(self.scroll_y() + dy);
        cx.notify();
    }

    fn go_to_page(&mut self, page: usize, cx: &mut Context<Self>) {
        if self.tops.is_empty() {
            return;
        }
        let page = page.min(self.tops.len() - 1);
        self.scroll_to_y(self.tops[page] - GAP);
        cx.notify();
    }

    fn open_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.engine.is_none() {
            return;
        }
        self.close_find(window, cx);
        self.goto_open = true;
        self.goto_input.update(cx, |input, cx| input.clear(cx));
        let focus = self.goto_input.read(cx).focus_handle_ref().clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    fn close_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.goto_open {
            self.goto_open = false;
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// Escape in the go-to-page field closes the panel.
    fn escape_goto(&mut self, cx: &mut Context<Self>) {
        self.goto_open = false;
        cx.defer(|cx| {
            cx.active_window().map(|window| {
                window
                    .update(cx, |_, window, cx| {
                        window.dispatch_action(Box::new(FocusPages), cx)
                    })
                    .ok()
            });
        });
        cx.notify();
    }

    fn submit_goto(&mut self, cx: &mut Context<Self>) {
        let text = self.goto_input.read(cx).text().trim().to_string();
        if let Ok(page) = text.parse::<usize>() {
            self.go_to_page(page.max(1) - 1, cx);
            self.goto_open = false;
            // Focus returns to the page surface on the next frame.
            cx.defer(|cx| {
                cx.active_window().map(|window| {
                    window
                        .update(cx, |_, window, cx| {
                            window.dispatch_action(Box::new(FocusPages), cx)
                        })
                        .ok()
                });
            });
            cx.notify();
        }
    }

    // ---- Rendering ----------------------------------------------------

    /// Starts renders for the pages near the viewport that lack a bitmap at
    /// their bucket: visible pages first, then one page either side.
    fn pump(&mut self, visible: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let count = self.sizes().len();
        let bucket = zoom::bucket_for(self.zoom);
        let mut order: Vec<usize> = visible.clone().collect();
        if visible.start > 0 {
            order.push(visible.start - 1);
        }
        if visible.end < count {
            order.push(visible.end);
        }
        for page in order {
            if self.in_flight.len() >= MAX_IN_FLIGHT {
                break;
            }
            let key = Key { page, bucket };
            if self.cache.contains(key) || self.in_flight.contains(&key) {
                continue;
            }
            self.in_flight.insert(key);
            let size = self.sizes()[page];
            let scale = zoom::render_scale(bucket, self.scale_factor, size.width, size.height);
            let engine = engine.clone();
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_spawn(async move { engine.render_page(page, scale) })
                    .await;
                this.update(cx, |this, cx| this.rendered(key, result, cx))
                    .ok();
            })
            .detach();
        }
    }

    fn rendered(
        &mut self,
        key: Key,
        result: Result<super::engine::PageBitmap, String>,
        cx: &mut Context<Self>,
    ) {
        self.in_flight.remove(&key);
        match result {
            Ok(bitmap) => {
                if let Some(buffer) =
                    image::RgbaImage::from_raw(bitmap.width, bitmap.height, bitmap.bgra)
                {
                    let bytes = buffer.as_raw().len();
                    let image = Arc::new(RenderImage::new([image::Frame::new(buffer)]));
                    if let Some(old) = self.cache.insert(key, image, bytes) {
                        cx.drop_image(old, None);
                    }
                    self.evict(cx);
                }
            }
            Err(error) => log::warn!("pdf: rendering page {}: {error}", key.page + 1),
        }
        if self.engine.as_ref().is_some_and(|e| e.missing_fonts()) {
            self.fonts_notice = true;
        }
        cx.notify();
    }

    fn evict(&mut self, cx: &mut Context<Self>) {
        let bucket = zoom::bucket_for(self.zoom);
        let around = self.pages_between(
            self.scroll_y() - self.viewport.height.as_f32(),
            self.scroll_y() + 2.0 * self.viewport.height.as_f32(),
        );
        // A page keeps its older bitmaps until the one at the current
        // bucket is there to replace them.
        let current: HashSet<usize> = around
            .clone()
            .filter(|page| {
                self.cache.contains(Key {
                    page: *page,
                    bucket,
                })
            })
            .collect();
        for image in self.cache.evict(|key| {
            around.contains(&key.page) && (key.bucket == bucket || !current.contains(&key.page))
        }) {
            cx.drop_image(image, None);
        }
    }

    // ---- Chrome ----------------------------------------------------

    fn page_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let count = self.sizes().len();
        FloatingToolbar::new("pdf-pages", "Pages").group(
            FloatingToolbarGroup::new().child(
                FloatingToolbarButton::new("pdf-page", "Go to page")
                    .text(format!("Page {} / {}", self.current + 1, count))
                    .shortcut(
                        nerve_ui::secondary!("g")
                            .replace("ctrl-", "Ctrl+")
                            .replace("cmd-", "⌘"),
                    )
                    .pressed(self.goto_open)
                    .on_click(move |_, window, cx| {
                        this.update(cx, |this, cx| {
                            if this.goto_open {
                                this.close_goto(window, cx);
                            } else {
                                this.open_goto(window, cx);
                            }
                        })
                    }),
            ),
        )
    }

    fn goto_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        FloatingPanel::new("pdf-goto", "Go to page")
            .size(FloatingPanelSize::Small)
            .child(
                div()
                    .h_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(TextInput::new(&self.goto_input)),
                    )
                    .child(FloatingToolbarText::new(format!(
                        "of {}",
                        self.sizes().len()
                    )))
                    .child(
                        FloatingToolbarButton::new("pdf-goto-close", "Close")
                            .icon(IconName::X)
                            .on_click(move |_, window, cx| {
                                this.update(cx, |this, cx| this.close_goto(window, cx))
                            }),
                    ),
            )
    }

    fn zoom_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let button = |id: &'static str,
                      label: &'static str,
                      icon: IconName,
                      shortcut: Option<&'static str>,
                      pressed: Option<bool>,
                      run: fn(&mut PdfView, &mut Context<PdfView>)| {
            let this = this.clone();
            let mut b = FloatingToolbarButton::new(id, label)
                .icon(icon)
                .on_click(move |_, _, cx| this.update(cx, run));
            if let Some(shortcut) = shortcut {
                b = b.shortcut(shortcut);
            }
            if let Some(pressed) = pressed {
                b = b.pressed(pressed);
            }
            b
        };
        let (primary, mod_key) = if nerve_ui::platform::Platform::current().is_mac() {
            ("⌘", "⌘")
        } else {
            ("Ctrl+", "Ctrl+")
        };
        let _ = mod_key;
        let plus: &'static str = Box::leak(format!("{primary}+").into_boxed_str());
        let minus: &'static str = Box::leak(format!("{primary}−").into_boxed_str());
        let bar = FloatingToolbar::new("pdf-zoom", "Zoom")
            .vertical()
            .group(
                FloatingToolbarGroup::new()
                    .child(button(
                        "pdf-zoom-in",
                        "Zoom in",
                        IconName::ZoomIn,
                        Some(plus),
                        None,
                        |t, cx| t.zoom_by(true, cx),
                    ))
                    .child(button(
                        "pdf-zoom-out",
                        "Zoom out",
                        IconName::ZoomOut,
                        Some(minus),
                        None,
                        |t, cx| t.zoom_by(false, cx),
                    )),
            )
            .group(
                FloatingToolbarGroup::new()
                    .child(button(
                        "pdf-fit-width",
                        "Fit width",
                        IconName::ArrowRightLeft,
                        None,
                        Some(self.mode == ZoomMode::FitWidth),
                        |t, cx| t.set_mode(ZoomMode::FitWidth, cx),
                    ))
                    .child(button(
                        "pdf-fit-page",
                        "Fit page",
                        IconName::Maximize2,
                        None,
                        Some(self.mode == ZoomMode::FitPage),
                        |t, cx| t.set_mode(ZoomMode::FitPage, cx),
                    )),
            );
        div()
            .h_flex()
            .items_end()
            .gap_1()
            .child(FloatingToolbar::new("pdf-zoom-level", "Zoom level").group(
                FloatingToolbarGroup::new().child(FloatingToolbarText::new(format!(
                    "{}%",
                    (self.zoom * 100.0).round() as i32
                ))),
            ))
            .child(bar)
    }

    fn password_panel(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (wrong, busy) = match self.state {
            State::Password { wrong, busy } => (wrong, busy),
            _ => (false, false),
        };
        let c = &cx.theme().colors;
        let this = cx.entity();
        let field_entity = cx.entity();
        FloatingPanel::new("pdf-password", "Password")
            .size(FloatingPanelSize::Small)
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .p_1()
                    .child(
                        Label::new(format!("{} is password protected", self.name))
                            .color(TextColor::Default),
                    )
                    .child(
                        div()
                            .id("pdf-password-row")
                            .h_flex()
                            .gap_1()
                            .on_key_down({
                                let this = field_entity.clone();
                                move |event, _, cx| {
                                    this.update(cx, |this, cx| {
                                        match this.password.on_key(event, cx) {
                                            KeyOutcome::Submit => this.submit_password(cx),
                                            KeyOutcome::Edited => {
                                                if let State::Password { wrong, .. } =
                                                    &mut this.state
                                                {
                                                    *wrong = false;
                                                }
                                                cx.notify()
                                            }
                                            KeyOutcome::Ignored => {}
                                        }
                                    });
                                    cx.stop_propagation();
                                }
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(self.password.render(window, cx, wrong)),
                            )
                            .child(
                                Button::new("pdf-password-open", "Open")
                                    .style(ButtonStyle::Filled)
                                    .size(ControlSize::Medium)
                                    .disabled(busy || self.password.is_empty())
                                    .on_click(move |_, _, cx| {
                                        this.update(cx, |this, cx| this.submit_password(cx))
                                    }),
                            ),
                    )
                    .when(wrong, |el| {
                        el.child(
                            div()
                                .text_role(TextRole::Caption)
                                .text_color(c.destructive.fg)
                                .child("That password didn't open the file."),
                        )
                    }),
            )
    }

    fn page_element(
        &self,
        ix: usize,
        content_width: f32,
        bucket: usize,
        cx: &App,
    ) -> impl IntoElement {
        let (width, height) = self.page_px(ix);
        let left = ((content_width - width) / 2.0).max(0.0);
        let mut page = div()
            .id(ElementId::named_usize("pdf-page", ix))
            .absolute()
            .left(px(left))
            .top(px(self.tops[ix]))
            .w(px(width))
            .h(px(height))
            // Pages are paper: white in every theme.
            .bg(gpui::white())
            .shadow_md()
            .overflow_hidden();
        if let Some((_, image)) = self.cache.best_for(ix, bucket) {
            page = page.child(
                img(ImageSource::Render(image.clone()))
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            );
        }
        if self.has_text(ix) {
            page = page.cursor_text();
        }
        let highlights = self.highlights(ix, cx);
        if !highlights.is_empty() {
            let scale = PX_PER_POINT * self.zoom;
            page = page.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        for (r, colour) in &highlights {
                            let corner = |x: f32, y: f32| {
                                point(
                                    bounds.origin.x + px(x * scale),
                                    bounds.origin.y + px(y * scale),
                                )
                            };
                            window.paint_quad(fill(
                                gpui::Bounds::from_corners(corner(r.x0, r.y0), corner(r.x1, r.y1)),
                                *colour,
                            ));
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        }
        page
    }
}

/// Moves focus back to the page surface.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = pdf_view, no_json)]
struct FocusPages;

impl Focusable for PdfView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PdfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let root = div()
            .id("pdf-view")
            .role(gpui::Role::Document)
            .aria_label(self.name.clone())
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .bg(c.surface.well);

        match &self.state {
            State::Opening => {
                return root.child(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Spinner::new().size(IconSize::Large).color(TextColor::Muted)),
                );
            }
            State::Failed(reason) => {
                return root.child(div().size_full().flex().child(
                    EmptyState::new("Can't show this PDF", reason.clone()).icon(IconName::FileText),
                ));
            }
            State::Password { .. } => {
                if self.focus_password {
                    self.focus_password = false;
                    window.focus(&self.password.focus, cx);
                }
                return root
                    .child(
                        div().size_full().flex().child(
                            EmptyState::new("Password required", "This PDF is encrypted.")
                                .icon(IconName::Lock),
                        ),
                    )
                    .child(FloatingLayer::new().top_start_below(self.password_panel(window, cx)));
            }
            State::Ready => {}
        }

        // Layout follows the surface's size: the fit modes re-fit when it
        // changes, and a new display scale re-renders everything.
        let bounds = self.scroll.bounds().size;
        let scale = window.scale_factor();
        if (scale - self.scale_factor).abs() > f32::EPSILON {
            self.scale_factor = scale;
            for image in self.cache.clear() {
                cx.drop_image(image, None);
            }
        }
        if bounds != self.viewport && bounds.width > px(0.) {
            let centre = self.scroll_y() + self.viewport.height.as_f32() / 2.0;
            let anchor = self.page_at(centre);
            let first = self.viewport.width <= px(0.);
            self.viewport = bounds;
            self.relayout((!first).then_some(anchor));
            cx.notify();
        }

        let top = self.scroll_y();
        let height = self.viewport.height.as_f32().max(1.0);
        self.current = self.page_at(top + height * 0.3).0;
        let near = self.pages_between(top - height * 0.5, top + height * 1.5);
        let on_screen = self.pages_between(top, top + height);
        self.pump(on_screen.clone(), cx);
        self.load_text(on_screen.start..near.end, cx);
        self.prepare_selection(window, cx);

        let bucket = zoom::bucket_for(self.zoom);
        let content_width = self.content_width();
        for ix in near.clone() {
            if let Some((found, _)) = self.cache.best_for(ix, bucket) {
                self.cache.touch(Key {
                    page: ix,
                    bucket: found,
                });
            }
        }
        let pages: Vec<_> = near
            .map(|ix| self.page_element(ix, content_width, bucket, cx))
            .collect();

        let surface = div()
            .id("pdf-scroll")
            .size_full()
            .overflow_scroll()
            .track_scroll(&self.scroll)
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, window, cx| {
                let m = &event.modifiers;
                if !(m.control || m.platform) {
                    return;
                }
                cx.stop_propagation();
                let delta = event.delta.pixel_delta(window.line_height());
                this.zoom_at(
                    nerve_ui::media::pan_zoom::wheel_factor(delta.y.as_f32()),
                    event.position,
                    cx,
                );
            }))
            .child(
                div()
                    .relative()
                    .w(px(content_width))
                    .h(px(self.total_height))
                    .children(pages),
            );

        let mut layer = FloatingLayer::new().top_start(self.page_toolbar(cx));
        if self.goto_open {
            layer = layer.top_start_below(self.goto_panel(cx));
        }
        if self.find.open {
            layer = layer.top_end_below(div().pr_2().child(self.find_panel(cx)));
        }
        layer = layer.bottom_end(self.zoom_bar(cx));
        if self.fonts_notice {
            let this = cx.entity();
            layer = layer.bottom_start(
                FloatingNotice::new("pdf-fonts", "Some text uses fonts that aren't installed")
                    .warning()
                    .on_dismiss(move |_, _, cx| {
                        this.update(cx, |this, cx| {
                            this.fonts_notice = false;
                            cx.notify()
                        })
                    }),
            );
        }

        let viewport_height = self.viewport.height.as_f32();
        let view = cx.entity().downgrade();
        let pointer: PointerHandler = Rc::new(move |pointer, window, cx| {
            view.update(cx, |this, cx| this.on_pointer(pointer, window, cx))
                .unwrap_or(false)
        });
        root.on_action(
            cx.listener(move |this, _: &PageDown, _, cx| this.scroll_by(viewport_height * 0.9, cx)),
        )
        .on_action(
            cx.listener(move |this, _: &PageUp, _, cx| this.scroll_by(-viewport_height * 0.9, cx)),
        )
        .on_action(cx.listener(|this, _: &LineDown, _, cx| this.scroll_by(LINE, cx)))
        .on_action(cx.listener(|this, _: &LineUp, _, cx| this.scroll_by(-LINE, cx)))
        .on_action(cx.listener(|this, _: &FirstPage, _, cx| this.go_to_page(0, cx)))
        .on_action(cx.listener(|this, _: &LastPage, _, cx| {
            let last = this.sizes().len().saturating_sub(1);
            this.go_to_page(last, cx);
            this.scroll_by(f32::MAX / 4.0, cx);
        }))
        .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom_by(true, cx)))
        .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom_by(false, cx)))
        .on_action(
            cx.listener(|this, _: &ZoomActual, _, cx| this.set_mode(ZoomMode::Custom(1.0), cx)),
        )
        .on_action(
            cx.listener(|this, _: &ZoomFitWidth, _, cx| this.set_mode(ZoomMode::FitWidth, cx)),
        )
        .on_action(cx.listener(|this, _: &ZoomFitPage, _, cx| this.set_mode(ZoomMode::FitPage, cx)))
        .on_action(cx.listener(|this, _: &GoToPage, window, cx| this.open_goto(window, cx)))
        .on_action(cx.listener(|this, _: &Escape, window, cx| {
            if this.find.open {
                this.close_find(window, cx);
            } else if this.goto_open {
                this.close_goto(window, cx);
            } else {
                this.clear_selection(cx);
            }
        }))
        .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
        .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
        .on_action(cx.listener(|this, _: &Find, window, cx| this.open_find(window, cx)))
        .on_action(cx.listener(|this, _: &FindNext, window, cx| this.find_again(true, window, cx)))
        .on_action(
            cx.listener(|this, _: &FindPrevious, window, cx| this.find_again(false, window, cx)),
        )
        .on_action(cx.listener(|this, _: &FocusPages, window, cx| {
            window.focus(&this.focus, cx);
        }))
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                window.focus(&this.focus, cx);
            }),
        )
        .on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                window.focus(&this.focus, cx);
                this.menu = Some(event.position);
                cx.notify();
            }),
        )
        .child(
            div()
                .size_full()
                .relative()
                .child(PointerLayer::new(surface, pointer))
                .vertical_scrollbar("pdf-scrollbar", &self.scroll)
                .horizontal_scrollbar("pdf-scrollbar-x", &self.scroll),
        )
        .child(layer)
        .children(self.context_menu(cx))
    }
}
