//! A pan/zoom view of content with a natural size (ui-kit's
//! `ZoomableMedia`): images, diagrams, SVG. Drag pans; Ctrl/Cmd+wheel or a
//! pinch zooms at the pointer (any wheel while wheel zoom is on); a double
//! click toggles fit and actual size; `+ - 0 1 f` work while it has focus.
//!
//! On a touchscreen one finger pans what is larger than the view, two fingers
//! zoom and pan, and a double tap is a double click. While everything is in
//! view, one finger scrolls the page around it.
//!
//! Its [`FloatingLayer`] holds the info readout (top start), the host's
//! actions and full screen (top end), notices (bottom start) and the zoom
//! controls (bottom end).

use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, CursorStyle, DispatchPhase, ElementId, Entity,
    FocusHandle, HitboxBehavior, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PinchEvent, Pixels, Point,
    RenderOnce, ScrollEvent, ScrollSource, SharedString, StatefulInteractiveElement, Styled,
    TouchDragEvent, TouchPhase, Window, canvas, div, fill, point, px, size,
};

use super::pan_zoom::{
    Extent, FIT_PADDING, MAX_SCALE, MIN_SCALE, Transform, ZOOM_STEP, centered, fit, overflows,
    pan_within, wheel_factor, zoom_at,
};
use crate::components::{
    FloatingLayer, FloatingToolbar, FloatingToolbarButton, FloatingToolbarGroup,
    FloatingToolbarText,
};
use crate::icon::IconName;
use crate::theme::ActiveTheme;

/// How long the zoom level stays up after a zoom.
const ZOOM_LABEL_DURATION: Duration = Duration::from_millis(1200);
/// A zoom is settled (worth a sharp re-render) after this long without one.
const SETTLE_DELAY: Duration = Duration::from_millis(150);
/// How long a copy action shows its check mark.
const COPIED_DURATION: Duration = Duration::from_millis(1500);
/// A finger that moves less is a tap.
const TAP_SLOP: f64 = 8.;
/// Two taps this close in time and place are a double tap.
const DOUBLE_TAP: Duration = Duration::from_millis(350);
const DOUBLE_TAP_SLOP: f64 = 40.;
/// Side of a transparency checkerboard square.
const CHECKER: f32 = 8.;

pub type MediaAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// Where the content is drawn, for content that renders per zoom (rasters
/// of vector content).
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    /// Logical size on screen, snapped to device pixels.
    pub size: gpui::Size<Pixels>,
    /// Logical pixels per natural pixel.
    pub scale: f32,
    /// No zoom for a moment: render sharp now (during a gesture, reuse
    /// what is ready instead).
    pub settled: bool,
}

type ContentFn = Box<dyn FnOnce(Placement, &mut Window, &mut App) -> AnyElement>;

#[derive(IntoElement)]
pub struct ZoomableMedia {
    id: ElementId,
    label: SharedString,
    content_size: Option<Extent>,
    content: Option<ContentFn>,
    overlay: Option<AnyElement>,
    info: Option<SharedString>,
    top_start: Vec<AnyElement>,
    top_end: Vec<AnyElement>,
    notices: Vec<AnyElement>,
    fit_padding: f32,
    max_fit_scale: f32,
    wheel_zoom: bool,
    transparency_toggle: bool,
    background: Option<Hsla>,
    copy: Option<(SharedString, MediaAction)>,
    download: Option<(SharedString, MediaAction)>,
    open: Option<(SharedString, MediaAction)>,
    full_screen: Option<(bool, MediaAction)>,
}

impl ZoomableMedia {
    /// `label` names the view ("Mermaid diagram"). Fills its parent; give
    /// the parent a size.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            content_size: None,
            content: None,
            overlay: None,
            info: None,
            top_start: Vec::new(),
            top_end: Vec::new(),
            notices: Vec::new(),
            fit_padding: FIT_PADDING,
            max_fit_scale: MAX_SCALE,
            wheel_zoom: false,
            transparency_toggle: false,
            background: None,
            copy: None,
            download: None,
            open: None,
            full_screen: None,
        }
    }

    /// The content at its natural size (logical pixels); `render` draws it
    /// filling the placement it is given. Without content (still loading,
    /// failed) there are no gestures or toolbars.
    pub fn content(
        mut self,
        width: f32,
        height: f32,
        render: impl FnOnce(Placement, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        if width > 0. && height > 0. {
            self.content_size = Some(Extent { width, height });
            self.content = Some(Box::new(render));
        }
        self
    }

    /// Loading or error state drawn over the viewport.
    pub fn overlay(mut self, overlay: impl IntoElement) -> Self {
        self.overlay = Some(overlay.into_any_element());
        self
    }

    /// Short readout in the top-start corner (pixel dimensions).
    pub fn info(mut self, info: impl Into<SharedString>) -> Self {
        self.info = Some(info.into());
        self
    }

    /// The host's own item in the top-start corner (the Rendered/Source
    /// switch of a file tab), before the readout. Shown while there is no
    /// content too.
    pub fn top_start(mut self, item: impl IntoElement) -> Self {
        self.top_start.push(item.into_any_element());
        self
    }

    /// The host's own item in the top-end corner, after the actions (Save,
    /// More). Shown while there is no content too.
    pub fn top_end(mut self, item: impl IntoElement) -> Self {
        self.top_end.push(item.into_any_element());
        self
    }

    /// A `FloatingNotice` in the bottom-start corner.
    pub fn notice(mut self, notice: impl IntoElement) -> Self {
        self.notices.push(notice.into_any_element());
        self
    }

    pub fn fit_padding(mut self, padding: f32) -> Self {
        self.fit_padding = padding;
        self
    }

    /// Upper bound for "fit"; images use 1 so small ones aren't upscaled.
    pub fn max_fit_scale(mut self, scale: f32) -> Self {
        self.max_fit_scale = scale;
        self
    }

    /// Whether a plain wheel zooms at first (Ctrl/Cmd+wheel always does).
    pub fn wheel_zoom(mut self, on: bool) -> Self {
        self.wheel_zoom = on;
        self
    }

    /// Offers a transparency checkerboard toggle (raster images, SVG).
    pub fn transparency_toggle(mut self) -> Self {
        self.transparency_toggle = true;
        self
    }

    /// The viewport's colour (default: the editor surface).
    pub fn background(mut self, color: Hsla) -> Self {
        self.background = Some(color);
        self
    }

    pub fn on_copy(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.copy = Some((label.into(), Rc::new(handler)));
        self
    }

    pub fn on_download(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.download = Some((label.into(), Rc::new(handler)));
        self
    }

    pub fn on_open(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.open = Some((label.into(), Rc::new(handler)));
        self
    }

    /// The full-screen toggle (`F`); `active` while this view is the full
    /// screen one. The host shows or leaves the full-screen view.
    pub fn full_screen(
        mut self,
        active: bool,
        toggle: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.full_screen = Some((active, Rc::new(toggle)));
        self
    }
}

struct Drag {
    pointer: Point<Pixels>,
    view: Transform,
}

/// One finger on content that is larger than the view.
struct Finger {
    /// Where the pan is measured from, and the view then.
    from: Point<Pixels>,
    view: Transform,
    /// It moved or was part of a pinch, so it is no tap.
    moved: bool,
}

/// Per-view state; lives while the view is on screen.
struct ZoomState {
    view: Transform,
    /// Refit when the viewport or content changes; any manual zoom or pan
    /// turns it off.
    auto_fit: bool,
    wheel_zoom: bool,
    checkerboard: bool,
    viewport: Option<Bounds<Pixels>>,
    content: Option<Extent>,
    fit_padding: f32,
    max_fit_scale: f32,
    drag: Option<Drag>,
    finger: Option<Finger>,
    /// The middle of the two fingers of a running pinch.
    pinch: Option<Point<Pixels>>,
    /// The fingers on the screen pinched: what the last one does until it
    /// lifts does not scroll the page.
    pinched: bool,
    last_tap: Option<(Instant, Point<Pixels>)>,
    settled: bool,
    zoom_label: bool,
    zoom_generation: u32,
    controls_hovered: bool,
    copied: bool,
    focus: FocusHandle,
}

impl ZoomState {
    fn viewport_extent(&self) -> Option<Extent> {
        self.viewport.map(|b| Extent {
            width: f32::from(b.size.width),
            height: f32::from(b.size.height),
        })
    }

    /// Records the laid-out viewport, refitting if fitting. Returns whether
    /// the content has to be drawn again.
    fn layout(&mut self, viewport: Bounds<Pixels>, content: Extent) -> bool {
        let changed =
            self.viewport.map(|b| b.size) != Some(viewport.size) || self.content != Some(content);
        self.viewport = Some(viewport);
        self.content = Some(content);
        let refit = changed && self.auto_fit;
        if refit {
            self.fit_now();
        }
        refit
    }

    fn fit_now(&mut self) {
        if let (Some(viewport), Some(content)) = (self.viewport_extent(), self.content) {
            self.view = fit(viewport, content, self.fit_padding, self.max_fit_scale);
        }
    }

    fn user_fit(&mut self, cx: &mut Context<Self>) {
        self.auto_fit = true;
        self.fit_now();
        self.zoomed(cx);
    }

    fn actual_size(&mut self, cx: &mut Context<Self>) {
        if let (Some(viewport), Some(content)) = (self.viewport_extent(), self.content) {
            self.view = centered(viewport, content, 1.);
            self.auto_fit = false;
            self.zoomed(cx);
        }
    }

    fn toggle_fit_actual(&mut self, cx: &mut Context<Self>) {
        if self.auto_fit {
            self.actual_size(cx);
        } else {
            self.user_fit(cx);
        }
    }

    /// Zooms to `scale` around a window position, or the viewport's centre.
    fn zoom(&mut self, scale: f32, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let Some(viewport) = self.viewport else {
            return;
        };
        let point = at.unwrap_or_else(|| viewport.center()) - viewport.origin;
        self.view = zoom_at(self.view, scale, f32::from(point.x), f32::from(point.y));
        self.auto_fit = false;
        self.zoomed(cx);
    }

    fn step_zoom(&mut self, zoom_in: bool, cx: &mut Context<Self>) {
        let factor = if zoom_in { ZOOM_STEP } else { 1. / ZOOM_STEP };
        self.zoom(self.view.scale * factor, None, cx);
    }

    /// Shows the zoom level for a moment and unsettles the view until the
    /// zoom pauses.
    fn zoomed(&mut self, cx: &mut Context<Self>) {
        self.zoom_label = true;
        self.settled = false;
        self.zoom_generation = self.zoom_generation.wrapping_add(1);
        let generation = self.zoom_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE_DELAY).await;
            let current = this
                .update(cx, |this, cx| {
                    if this.zoom_generation == generation {
                        this.settled = true;
                        cx.notify();
                    }
                    this.zoom_generation == generation
                })
                .unwrap_or(false);
            if !current {
                return;
            }
            cx.background_executor()
                .timer(ZOOM_LABEL_DURATION - SETTLE_DELAY)
                .await;
            this.update(cx, |this, cx| {
                if this.zoom_generation == generation {
                    this.zoom_label = false;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Follows a drag; a move without the button down (its release was
    /// missed) ends it.
    fn drag_to(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            self.end_drag(cx);
            return;
        }
        let delta = e.position - drag.pointer;
        self.view = Transform {
            scale: drag.view.scale,
            x: drag.view.x + f32::from(delta.x),
            y: drag.view.y + f32::from(delta.y),
        };
        self.auto_fit = false;
        cx.notify();
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    /// Pans by `delta` from `view`, keeping the content in reach.
    fn pan_from(&mut self, view: Transform, delta: Point<Pixels>) {
        if let (Some(viewport), Some(content)) = (self.viewport_extent(), self.content) {
            let by = (f32::from(delta.x), f32::from(delta.y));
            self.view = pan_within(view, by, viewport, content, self.fit_padding);
            self.auto_fit = false;
        }
    }

    /// A finger landed. Returns whether it is this view's: if not, its moves
    /// scroll the page and its tap is a click.
    fn finger_down(&mut self, at: Point<Pixels>) -> bool {
        self.pinched = false;
        let pannable = match (self.viewport_extent(), self.content) {
            (Some(viewport), Some(content)) => overflows(self.view, viewport, content),
            _ => false,
        };
        self.finger = pannable.then_some(Finger {
            from: at,
            view: self.view,
            moved: false,
        });
        pannable
    }

    fn finger_moved(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(finger) = &mut self.finger else {
            return;
        };
        // The pinch moves the view, and the pan goes on from where it ends.
        if self.pinch.is_some() {
            finger.from = at;
            finger.moved = true;
            return;
        }
        let delta = at - finger.from;
        if !finger.moved && delta.magnitude() < TAP_SLOP {
            return;
        }
        finger.moved = true;
        let view = finger.view;
        self.pan_from(view, delta);
        cx.notify();
    }

    fn finger_up(&mut self, at: Point<Pixels>, tapped: bool, cx: &mut Context<Self>) {
        let Some(finger) = self.finger.take() else {
            return;
        };
        if !tapped || finger.moved || self.pinched {
            self.last_tap = None;
            return;
        }
        let double = self.last_tap.take().is_some_and(|(when, place)| {
            when.elapsed() < DOUBLE_TAP && (at - place).magnitude() < DOUBLE_TAP_SLOP
        });
        if double {
            self.toggle_fit_actual(cx);
        } else {
            self.last_tap = Some((Instant::now(), at));
        }
    }

    /// Zooms at the middle of the fingers and moves with it. A trackpad's
    /// pinch stays at the pointer.
    fn pinch(&mut self, e: &PinchEvent, cx: &mut Context<Self>) {
        match e.phase {
            TouchPhase::Started => {
                self.pinch = Some(e.position);
                self.pinched = true;
            }
            TouchPhase::Moved => {
                // Some trackpads report no start.
                if let Some(middle) = &mut self.pinch {
                    let delta = e.position - *middle;
                    *middle = e.position;
                    self.pan_from(self.view, delta);
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => self.pinch = None,
        }
        if e.delta != 0. {
            self.zoom(self.view.scale * (1. + e.delta), Some(e.position), cx);
        }
        if let Some(finger) = &mut self.finger {
            finger.view = self.view;
        }
        cx.notify();
    }

    fn copied(&mut self, cx: &mut Context<Self>) {
        self.copied = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_DURATION).await;
            this.update(cx, |this, cx| {
                this.copied = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl RenderOnce for ZoomableMedia {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (wheel_zoom, fit_padding, max_fit_scale) =
            (self.wheel_zoom, self.fit_padding, self.max_fit_scale);
        let state = window.use_keyed_state(self.id.clone(), cx, move |_, cx| ZoomState {
            view: Transform::default(),
            auto_fit: true,
            wheel_zoom,
            checkerboard: false,
            viewport: None,
            content: None,
            fit_padding,
            max_fit_scale,
            drag: None,
            finger: None,
            pinch: None,
            pinched: false,
            last_tap: None,
            settled: true,
            zoom_label: false,
            zoom_generation: 0,
            controls_hovered: false,
            copied: false,
            focus: cx.focus_handle(),
        });
        let c = cx.theme().colors.clone();
        let root = div()
            .id(self.id.clone())
            .role(gpui::Role::Group)
            .aria_label(self.label.clone())
            .relative()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .bg(self.background.unwrap_or(c.surface.editor));
        let (Some(content_size), Some(content)) = (self.content_size, self.content) else {
            let mut layer = FloatingLayer::new();
            for item in self.top_start {
                layer = layer.top_start(item);
            }
            for item in self.top_end {
                layer = layer.top_end(item);
            }
            for notice in self.notices {
                layer = layer.bottom_start(notice);
            }
            return root.children(self.overlay).child(layer).into_any_element();
        };

        let s = state.read(cx);
        let view = s.view;
        let laid_out = s.viewport.is_some();
        let dragging = s.drag.is_some();
        let checkerboard = s.checkerboard;
        let focus = s.focus.clone();
        let settled = s.settled;

        // Snapped to device pixels, so a raster drawn at this size is not
        // resampled.
        let sf = window.scale_factor();
        let snap = |v: f32| (v * sf).round() / sf;
        let snap_down = |v: f32| (v * sf).floor() / sf;
        let placement = Placement {
            size: size(
                px(snap_down(content_size.width * view.scale)),
                px(snap_down(content_size.height * view.scale)),
            ),
            scale: view.scale,
            settled,
        };
        let picture = laid_out.then(|| {
            div()
                .absolute()
                .left(px(snap(view.x)))
                .top(px(snap(view.y)))
                .w(placement.size.width)
                .h(placement.size.height)
                .child(content(placement, window, cx))
        });

        // Records the viewport's bounds after layout, paints the checkerboard
        // and follows a finger; while dragging, follows the pointer anywhere.
        let checker_color = c.ghost.hover;
        let measure = {
            let measured = state.clone();
            let painting = state.clone();
            canvas(
                move |bounds, window, cx| {
                    if measured.update(cx, |s, _| s.layout(bounds, content_size)) {
                        // gpui draws no frame for a notification sent while
                        // it draws, so it waits for the end of this one.
                        window.defer(cx, move |_, cx| measured.update(cx, |_, cx| cx.notify()));
                    }
                    window.insert_hitbox(bounds, HitboxBehavior::Normal)
                },
                move |bounds, hitbox, window, cx| {
                    if checkerboard {
                        paint_checkerboard(bounds, checker_color, window);
                    }
                    let touched = painting.clone();
                    window.on_mouse_event(move |e: &TouchDragEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        if e.phase == TouchPhase::Started {
                            let ours = hitbox.is_hovered(window)
                                && touched.update(cx, |s, _| s.finger_down(e.position));
                            if ours {
                                crate::touch::claim(window, cx);
                            }
                            return;
                        }
                        touched.update(cx, |s, cx| match e.phase {
                            TouchPhase::Moved => s.finger_moved(e.position, cx),
                            phase => s.finger_up(e.position, phase == TouchPhase::Ended, cx),
                        });
                    });
                    if painting.read(cx).drag.is_none() {
                        return;
                    }
                    let moving = painting.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            moving.update(cx, |s, cx| s.drag_to(e, cx));
                        }
                    });
                    let releasing = painting.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            releasing.update(cx, |s, cx| s.end_drag(cx));
                        }
                    });
                },
            )
            .absolute()
            .size_full()
        };

        let full_screen = self.full_screen.clone();
        let viewport = div()
            .id((self.id.clone(), "viewport"))
            .absolute()
            .inset_0()
            .track_focus(&focus)
            .cursor(if dragging {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
            .child(measure)
            .children(picture)
            .on_mouse_down(MouseButton::Left, {
                let state = state.clone();
                let focus = focus.clone();
                move |e: &MouseDownEvent, window, cx| {
                    window.focus(&focus, cx);
                    state.update(cx, |s, cx| {
                        if e.click_count == 2 {
                            s.drag = None;
                            s.toggle_fit_actual(cx);
                        } else {
                            s.drag = Some(Drag {
                                pointer: e.position,
                                view: s.view,
                            });
                            cx.notify();
                        }
                    });
                }
            })
            .on_mouse_up(MouseButton::Left, {
                let state = state.clone();
                move |_, _, cx| state.update(cx, |s, cx| s.end_drag(cx))
            })
            .on_scroll({
                let state = state.clone();
                move |e: &ScrollEvent, window, cx| {
                    // A finger that is not panning: the page's, never a zoom.
                    if e.source == ScrollSource::Touch {
                        if state.read(cx).pinched {
                            cx.stop_propagation();
                        }
                        return;
                    }
                    let zooming = e.modifiers.control || e.modifiers.platform;
                    if !zooming && !state.read(cx).wheel_zoom {
                        return;
                    }
                    cx.stop_propagation();
                    let delta = e.delta.pixel_delta(window.line_height());
                    state.update(cx, |s, cx| {
                        let scale = s.view.scale * wheel_factor(f32::from(delta.y));
                        s.zoom(scale, Some(e.position), cx);
                    });
                }
            })
            .on_pinch({
                let state = state.clone();
                move |e: &PinchEvent, _, cx| {
                    cx.stop_propagation();
                    state.update(cx, |s, cx| s.pinch(e, cx));
                }
            })
            .on_key_down({
                let state = state.clone();
                move |e: &KeyDownEvent, window, cx| {
                    let m = &e.keystroke.modifiers;
                    if m.control || m.platform || m.alt {
                        return;
                    }
                    let key = e
                        .keystroke
                        .key_char
                        .clone()
                        .unwrap_or_else(|| e.keystroke.key.clone());
                    match key.as_str() {
                        "+" | "=" => state.update(cx, |s, cx| s.step_zoom(true, cx)),
                        "-" => state.update(cx, |s, cx| s.step_zoom(false, cx)),
                        "0" => state.update(cx, |s, cx| s.user_fit(cx)),
                        "1" => state.update(cx, |s, cx| s.actual_size(cx)),
                        "f" => match &full_screen {
                            Some((_, toggle)) => toggle(window, cx),
                            None => return,
                        },
                        _ => return,
                    }
                    cx.stop_propagation();
                }
            });

        let id = self.id.clone();
        let mut layer = FloatingLayer::new();
        for item in self.top_start {
            layer = layer.top_start(item);
        }
        layer = layer
            .top_end(actions(
                &id,
                &state,
                self.transparency_toggle,
                self.copy,
                self.download,
                self.full_screen,
                self.open,
                cx,
            ))
            .bottom_end(zoom_controls(&id, &state, cx));
        for item in self.top_end {
            layer = layer.top_end(item);
        }
        if let Some(info) = self.info {
            layer = layer.top_start(
                FloatingToolbar::new((id.clone(), "info"), "Details")
                    .group(FloatingToolbarGroup::new().child(FloatingToolbarText::new(info))),
            );
        }
        for notice in self.notices {
            layer = layer.bottom_start(notice);
        }
        root.child(viewport)
            .children(self.overlay)
            .child(layer)
            .into_any_element()
    }
}

#[allow(clippy::too_many_arguments)]
fn actions(
    id: &ElementId,
    state: &Entity<ZoomState>,
    transparency_toggle: bool,
    copy: Option<(SharedString, MediaAction)>,
    download: Option<(SharedString, MediaAction)>,
    full_screen: Option<(bool, MediaAction)>,
    open: Option<(SharedString, MediaAction)>,
    cx: &App,
) -> impl IntoElement {
    let s = state.read(cx);
    let run = |action: MediaAction| {
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| action(window, cx)
    };
    let mut toggles = FloatingToolbarGroup::new();
    if transparency_toggle {
        let state = state.clone();
        toggles = toggles.child(
            FloatingToolbarButton::new((id.clone(), "checkerboard"), "Show transparency")
                .icon(IconName::LayoutGrid)
                .pressed(s.checkerboard)
                .on_click(move |_, _, cx| {
                    state.update(cx, |s, cx| {
                        s.checkerboard = !s.checkerboard;
                        cx.notify();
                    })
                }),
        );
    }
    let mut group = FloatingToolbarGroup::new();
    if let Some((label, action)) = copy {
        let state = state.clone();
        group = group.child(
            FloatingToolbarButton::new((id.clone(), "copy"), label)
                .icon(if s.copied {
                    IconName::Check
                } else {
                    IconName::Copy
                })
                .on_click(move |_, window, cx| {
                    action(window, cx);
                    state.update(cx, |s, cx| s.copied(cx));
                }),
        );
    }
    if let Some((label, action)) = download {
        group = group.child(
            FloatingToolbarButton::new((id.clone(), "download"), label)
                .icon(IconName::Download)
                .on_click(run(action)),
        );
    }
    if let Some((active, action)) = full_screen {
        group = group.child(
            FloatingToolbarButton::new(
                (id.clone(), "full-screen"),
                if active {
                    "Exit full screen"
                } else {
                    "Full screen"
                },
            )
            .icon(if active {
                IconName::Minimize2
            } else {
                IconName::Maximize2
            })
            .shortcut("F")
            .on_click(run(action)),
        );
    }
    if let Some((label, action)) = open {
        group = group.child(
            FloatingToolbarButton::new((id.clone(), "open"), label)
                .icon(IconName::ExternalLink)
                .on_click(run(action)),
        );
    }
    FloatingToolbar::new((id.clone(), "actions"), "Actions")
        .group(toggles)
        .group(group)
}

/// The zoom level sits in its own pill so a changing value never resizes
/// the icon-only bar; the pill resets to actual size.
fn zoom_controls(id: &ElementId, state: &Entity<ZoomState>, cx: &App) -> impl IntoElement {
    let s = state.read(cx);
    let scale = s.view.scale;
    let show_level = s.zoom_label || s.controls_hovered;
    let on = |f: fn(&mut ZoomState, &mut Context<ZoomState>)| {
        let state = state.clone();
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| state.update(cx, f)
    };
    let hover = state.clone();
    div()
        .id((id.clone(), "zoom-controls"))
        .flex()
        .items_start()
        .gap_1p5()
        .on_hover(move |hovered, _, cx| {
            hover.update(cx, |s, cx| {
                s.controls_hovered = *hovered;
                cx.notify();
            })
        })
        .when(show_level, |row| {
            row.child(
                FloatingToolbar::new((id.clone(), "zoom-level"), "Zoom level").group(
                    FloatingToolbarGroup::new().child(
                        FloatingToolbarButton::new((id.clone(), "actual-size"), "Actual size")
                            .text(format!("{}%", (scale * 100.).round()))
                            .shortcut("1")
                            .on_click(on(|s, cx| s.actual_size(cx))),
                    ),
                ),
            )
        })
        .child(
            FloatingToolbar::new((id.clone(), "zoom"), "Zoom")
                .vertical()
                .group(
                    FloatingToolbarGroup::new()
                        .child(
                            FloatingToolbarButton::new((id.clone(), "zoom-in"), "Zoom in")
                                .icon(IconName::ZoomIn)
                                .shortcut("+")
                                .disabled(scale >= MAX_SCALE)
                                .on_click(on(|s, cx| s.step_zoom(true, cx))),
                        )
                        .child(
                            FloatingToolbarButton::new((id.clone(), "zoom-out"), "Zoom out")
                                .icon(IconName::ZoomOut)
                                .shortcut("-")
                                .disabled(scale <= MIN_SCALE)
                                .on_click(on(|s, cx| s.step_zoom(false, cx))),
                        ),
                )
                .group(
                    FloatingToolbarGroup::new()
                        .child(
                            FloatingToolbarButton::new((id.clone(), "fit"), "Fit to view")
                                .icon(IconName::Scan)
                                .shortcut("0")
                                .pressed(s.auto_fit)
                                .on_click(on(|s, cx| s.user_fit(cx))),
                        )
                        .child(
                            FloatingToolbarButton::new(
                                (id.clone(), "wheel-zoom"),
                                "Mouse wheel zoom (Ctrl+wheel always zooms)",
                            )
                            .icon(IconName::Mouse)
                            .pressed(s.wheel_zoom)
                            .on_click(on(|s, cx| {
                                s.wheel_zoom = !s.wheel_zoom;
                                cx.notify();
                            })),
                        ),
                ),
        )
}

fn paint_checkerboard(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let side = px(CHECKER);
    let columns = (f32::from(bounds.size.width) / CHECKER).ceil() as usize;
    let rows = (f32::from(bounds.size.height) / CHECKER).ceil() as usize;
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            let origin = bounds.origin + point(side * column as f32, side * row as f32);
            window.paint_quad(fill(Bounds::new(origin, size(side, side)), color));
        }
    }
}

#[cfg(test)]
#[path = "tests/zoomable.rs"]
mod tests;
