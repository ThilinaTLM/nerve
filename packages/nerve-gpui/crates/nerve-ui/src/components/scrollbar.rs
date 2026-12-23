//! `Scrollbar`: an auto-hiding overlay scrollbar for scroll containers and
//! lists. Ports the core of Zed's `ui::Scrollbar` (thumb geometry, track
//! click paging, proportional thumb drag, keyed state) and the web's
//! `autoHideScrollbar` behaviour.
//!
//! The bar is an absolute child that covers its container and paints a
//! 4 px thumb inside an 8 px lane on the right edge (vertical) or the bottom
//! edge (horizontal). It costs no layout. It
//! is hidden until the user shows intent: wheel, scroll keys, a pointer
//! within [`EDGE_REACH`] of the edge, or a drag. It lingers for
//! [`LINGER`], then fades out. Content growth never shows it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;
use web_time::Instant;

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId,
    IntoElement, KeystrokeEvent, ListState, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, ScrollEvent, ScrollHandle, Size, Style,
    Subscription, Task, UniformListScrollHandle, Window, point, px, relative, size,
};

use crate::theme::ActiveTheme;

/// Width of the lane the pointer interacts with.
const LANE_WIDTH: f32 = 8.0;
/// Visible thumb width, centred in the lane (2 px inset each side).
const THUMB_WIDTH: f32 = 4.0;
/// Shortest thumb, so it stays grabbable in very long content.
const MIN_THUMB: f32 = 48.0;
/// Pointer distance from the bar's edge that counts as reaching for it.
const EDGE_REACH: f32 = 16.0;

/// How long the bar stays after the last intent.
const LINGER: Duration = Duration::from_millis(1000);
const FADE_OUT: Duration = Duration::from_millis(200);
const FADE_IN: Duration = Duration::from_millis(80);
/// A scroll key counts as the cause of an offset change for this long.
const KEY_CAUSE: Duration = Duration::from_millis(200);

const SCROLL_KEYS: [&str; 7] = ["up", "down", "pageup", "pagedown", "home", "end", "space"];

/// What a [`Scrollbar`] needs from a scrollable thing. Offsets follow gpui:
/// `offset().y` runs from `0` (top) to `-max_offset().y` (bottom).
pub trait ScrollableHandle: Clone + 'static {
    fn offset(&self) -> Point<Pixels>;
    fn max_offset(&self) -> Point<Pixels>;
    fn set_offset(&self, offset: Point<Pixels>);
    fn viewport(&self) -> Bounds<Pixels>;
    fn drag_started(&self) {}
    fn drag_ended(&self) {}
}

impl ScrollableHandle for ScrollHandle {
    fn offset(&self) -> Point<Pixels> {
        ScrollHandle::offset(self)
    }
    fn max_offset(&self) -> Point<Pixels> {
        ScrollHandle::max_offset(self)
    }
    fn set_offset(&self, offset: Point<Pixels>) {
        ScrollHandle::set_offset(self, offset)
    }
    fn viewport(&self) -> Bounds<Pixels> {
        self.bounds()
    }
}

impl ScrollableHandle for UniformListScrollHandle {
    fn offset(&self) -> Point<Pixels> {
        self.0.borrow().base_handle.offset()
    }
    fn max_offset(&self) -> Point<Pixels> {
        self.0.borrow().base_handle.max_offset()
    }
    fn set_offset(&self, offset: Point<Pixels>) {
        self.0.borrow().base_handle.set_offset(offset)
    }
    fn viewport(&self) -> Bounds<Pixels> {
        self.0.borrow().base_handle.bounds()
    }
}

impl ScrollableHandle for ListState {
    fn offset(&self) -> Point<Pixels> {
        self.scroll_px_offset_for_scrollbar()
    }
    fn max_offset(&self) -> Point<Pixels> {
        self.max_offset_for_scrollbar()
    }
    fn set_offset(&self, offset: Point<Pixels>) {
        self.set_offset_from_scrollbar(offset)
    }
    fn viewport(&self) -> Bounds<Pixels> {
        self.viewport_bounds()
    }
    fn drag_started(&self) {
        self.scrollbar_drag_started()
    }
    fn drag_ended(&self) {
        self.scrollbar_drag_ended()
    }
}

/// `.vertical_scrollbar(id, &handle)` / `.horizontal_scrollbar(..)` on any
/// container.
pub trait ScrollbarExt: ParentElement + Sized {
    /// Adds a [`Scrollbar`] over this container. The container must be
    /// `relative()` and track `handle` (`track_scroll`, or be the list).
    fn vertical_scrollbar<H: ScrollableHandle>(self, id: impl Into<ElementId>, handle: &H) -> Self {
        let mut this = self;
        this.extend(std::iter::once(
            Scrollbar::new(id, handle.clone()).into_any_element(),
        ));
        this
    }

    /// Adds a horizontal [`Scrollbar`] along the bottom edge; it shows only
    /// when the content is wider than the container.
    fn horizontal_scrollbar<H: ScrollableHandle>(
        self,
        id: impl Into<ElementId>,
        handle: &H,
    ) -> Self {
        let mut this = self;
        this.extend(std::iter::once(
            Scrollbar::new(id, handle.clone())
                .axis(ScrollAxis::Horizontal)
                .into_any_element(),
        ));
        this
    }
}

/// Which way a [`Scrollbar`] scrolls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollAxis {
    #[default]
    Vertical,
    Horizontal,
}

impl ScrollAxis {
    fn of(self, p: Point<Pixels>) -> Pixels {
        match self {
            ScrollAxis::Vertical => p.y,
            ScrollAxis::Horizontal => p.x,
        }
    }

    fn len(self, s: Size<Pixels>) -> Pixels {
        match self {
            ScrollAxis::Vertical => s.height,
            ScrollAxis::Horizontal => s.width,
        }
    }

    /// `p` with this axis set to `v`.
    fn with(self, p: Point<Pixels>, v: Pixels) -> Point<Pixels> {
        match self {
            ScrollAxis::Vertical => point(p.x, v),
            ScrollAxis::Horizontal => point(v, p.y),
        }
    }

    /// The lane along the bar's edge. A horizontal lane leaves the corner
    /// to the vertical one.
    fn lane(self, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        match self {
            ScrollAxis::Vertical => Bounds::from_corners(
                point(bounds.right() - px(LANE_WIDTH), bounds.top()),
                bounds.bottom_right(),
            ),
            ScrollAxis::Horizontal => Bounds::from_corners(
                point(bounds.left(), bounds.bottom() - px(LANE_WIDTH)),
                point(bounds.right() - px(LANE_WIDTH), bounds.bottom()),
            ),
        }
    }

    /// The pointer's distance from the bar's edge, inward.
    fn distance_from_edge(self, bounds: Bounds<Pixels>, p: Point<Pixels>) -> f32 {
        f32::from(match self {
            ScrollAxis::Vertical => bounds.right() - p.x,
            ScrollAxis::Horizontal => bounds.bottom() - p.y,
        })
    }
}

impl<T: ParentElement + Sized> ScrollbarExt for T {}

// ---- Pure rules --------------------------------------------------------

/// Thumb placement along a track, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Thumb {
    start: f32,
    len: f32,
}

/// The thumb for a viewport scrolled `offset` px (`0..=max`) into content of
/// `viewport + max` px. `None` when nothing scrolls.
fn thumb_geometry(track: f32, viewport: f32, max: f32, offset: f32, min_len: f32) -> Option<Thumb> {
    if track <= 0.0 || viewport <= 0.0 || max <= 0.0 {
        return None;
    }
    let content = viewport + max;
    let len = (track * viewport / content)
        .max(min_len.min(track))
        .min(track);
    let travel = track - len;
    let start = travel * (offset / max).clamp(0.0, 1.0);
    Some(Thumb { start, len })
}

/// The content offset for a thumb whose top sits at `start`.
fn offset_for_thumb_start(start: f32, thumb_len: f32, track: f32, max: f32) -> f32 {
    let travel = track - thumb_len;
    if travel <= 0.0 {
        return 0.0;
    }
    (start / travel).clamp(0.0, 1.0) * max
}

/// A click on the track (outside the thumb) pages one viewport toward it.
fn page_offset(offset: f32, viewport: f32, max: f32, click: f32, thumb: Thumb) -> f32 {
    let target = if click < thumb.start {
        offset - viewport
    } else {
        offset + viewport
    };
    target.clamp(0.0, max)
}

/// Where the pointer is relative to the bar's edge of the container.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Reach {
    near_edge: bool,
    in_lane: bool,
}

fn reach(distance_from_right: f32, within_vertically: bool) -> Reach {
    let inside = within_vertically && distance_from_right >= 0.0;
    Reach {
        near_edge: inside && distance_from_right <= EDGE_REACH,
        in_lane: inside && distance_from_right <= LANE_WIDTH,
    }
}

/// Whether the bar should be (becoming) visible.
fn wants_visible(since_intent: Option<Duration>, held: bool) -> bool {
    held || since_intent.is_some_and(|elapsed| elapsed < LINGER)
}

/// Advances opacity toward its target. Reduced motion jumps.
fn step_opacity(opacity: f32, visible: bool, dt: Duration, reduce_motion: bool) -> f32 {
    let target = if visible { 1.0 } else { 0.0 };
    if reduce_motion {
        return target;
    }
    let fade = if visible { FADE_IN } else { FADE_OUT };
    let step = dt.as_secs_f32() / fade.as_secs_f32();
    if visible {
        (opacity + step).min(1.0)
    } else {
        (opacity - step).max(0.0)
    }
}

/// Whether the next frame must be drawn: only while opacity is still moving
/// toward its target. A fully shown or hidden bar needs none.
fn needs_frame(opacity: f32, visible: bool) -> bool {
    opacity != if visible { 1.0 } else { 0.0 }
}

/// Time left before a shown, un-held bar starts fading, if a wake-up is due.
fn linger_remaining(since_intent: Duration) -> Option<Duration> {
    LINGER.checked_sub(since_intent).filter(|d| !d.is_zero())
}

// ---- State -------------------------------------------------------------

#[derive(Default)]
struct State {
    opacity: f32,
    last_tick: Option<Instant>,
    last_intent: Option<Instant>,
    last_offset: f32,
    key_at: Option<Instant>,
    reach: Reach,
    thumb_hovered: bool,
    /// Pointer offset inside the thumb at the start of a drag.
    drag_grab: Option<f32>,
    keys: Option<Subscription>,
    /// Intent the pending wake-up was scheduled for.
    wake_for: Option<Instant>,
    wake: Option<Task<()>>,
}

impl State {
    fn held(&self) -> bool {
        self.reach.in_lane || self.drag_grab.is_some()
    }
}

type Shared = Rc<RefCell<State>>;

/// An overlay scrollbar. Add it as the last child of a `relative()`
/// container that scrolls `handle`.
pub struct Scrollbar<H: ScrollableHandle> {
    id: ElementId,
    handle: H,
    axis: ScrollAxis,
}

impl<H: ScrollableHandle> Scrollbar<H> {
    pub fn new(id: impl Into<ElementId>, handle: H) -> Self {
        Self {
            id: id.into(),
            handle,
            axis: ScrollAxis::Vertical,
        }
    }

    pub fn axis(mut self, axis: ScrollAxis) -> Self {
        self.axis = axis;
        self
    }
}

pub struct ScrollbarPrepaint {
    state: Shared,
    hitbox: Hitbox,
}

fn observe_keys(state: &Shared, cx: &mut App) -> Subscription {
    let weak: Weak<RefCell<State>> = Rc::downgrade(state);
    cx.observe_keystrokes(move |event: &KeystrokeEvent, _, _| {
        let key = event.keystroke.key.as_str();
        if let Some(state) = weak.upgrade()
            && SCROLL_KEYS.contains(&key)
        {
            state.borrow_mut().key_at = Some(Instant::now());
        }
    })
}

impl<H: ScrollableHandle> Element for Scrollbar<H> {
    type RequestLayoutState = ();
    type PrepaintState = Option<ScrollbarPrepaint>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (gpui::LayoutId, ()) {
        let style = Style {
            position: gpui::Position::Absolute,
            inset: gpui::Edges::default(),
            size: size(relative(1.), relative(1.)).map(Into::into),
            ..Default::default()
        };
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let id = id?;
        let state = window.with_element_state(id, |state: Option<Shared>, _| {
            let state = state.unwrap_or_else(|| {
                let state = Shared::default();
                let keys = observe_keys(&state, cx);
                state.borrow_mut().keys = Some(keys);
                state
            });
            (state.clone(), state)
        });
        // The lane is not content: a press there reaches the scrollbar, not a
        // selection layer or row underneath. Before the bar's own hitbox so
        // that one stays hovered.
        if self.axis.of(self.handle.max_offset()) > px(0.) {
            window.insert_hitbox(
                self.axis.lane(bounds),
                HitboxBehavior::BlockMouseExceptScroll,
            );
        }
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        Some(ScrollbarPrepaint { state, hitbox })
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(ScrollbarPrepaint { state, hitbox }) = prepaint.take() else {
            return;
        };
        // Only the view that holds the scrolled content shows a change.
        let view = window.current_view();
        let handle = &self.handle;
        let axis = self.axis;
        let lane = axis.lane(bounds);
        let track = f32::from(axis.len(lane.size));
        let viewport = f32::from(axis.len(handle.viewport().size));
        let max = f32::from(axis.of(handle.max_offset()));
        let offset = (-f32::from(axis.of(handle.offset()))).clamp(0.0, max.max(0.0));
        let Some(thumb) = thumb_geometry(track, viewport, max, offset, MIN_THUMB) else {
            // Nothing to scroll: stay out of the way and forget old intent.
            let mut s = state.borrow_mut();
            let keys = s.keys.take();
            *s = State {
                keys,
                ..State::default()
            };
            return;
        };

        let now = Instant::now();
        let reduce_motion = cx.reduce_motion();
        let opacity = {
            let mut s = state.borrow_mut();
            // An offset change counts as intent only when a scroll key or a
            // drag caused it; growth and programmatic scrolls stay quiet.
            if (offset - s.last_offset).abs() > 0.5
                && s.key_at.is_some_and(|at| now - at < KEY_CAUSE)
            {
                s.last_intent = Some(now);
            }
            s.last_offset = offset;
            let visible = wants_visible(s.last_intent.map(|at| now - at), s.held());
            let dt = s.last_tick.map_or(Duration::ZERO, |at| now - at);
            s.opacity = step_opacity(s.opacity, visible, dt, reduce_motion);
            if needs_frame(s.opacity, visible) {
                s.last_tick = Some(now);
                window.request_animation_frame();
            } else {
                s.last_tick = None;
            }
            // Fully shown and not held: wake once when the linger ends.
            if visible
                && !s.held()
                && s.opacity == 1.0
                && s.wake_for != s.last_intent
                && let Some(intent) = s.last_intent
                && let Some(left) = linger_remaining(now - intent)
            {
                s.wake_for = Some(intent);
                s.wake = Some(window.spawn(cx, async move |cx| {
                    cx.background_executor().timer(left).await;
                    cx.update(|_, cx| cx.notify(view)).ok();
                }));
            }
            s.opacity
        };

        let inset = px((LANE_WIDTH - THUMB_WIDTH) / 2.0);
        let thumb_bounds = match axis {
            ScrollAxis::Vertical => Bounds::new(
                point(lane.left() + inset, lane.top() + px(thumb.start)),
                size(px(THUMB_WIDTH), px(thumb.len)),
            ),
            ScrollAxis::Horizontal => Bounds::new(
                point(lane.left() + px(thumb.start), lane.top() + inset),
                size(px(thumb.len), px(THUMB_WIDTH)),
            ),
        };

        if opacity > 0.0 {
            let colors = &cx.theme().colors;
            let hovered = state.borrow().thumb_hovered || state.borrow().drag_grab.is_some();
            let color = if hovered {
                colors.scrollbar_thumb_hover
            } else {
                colors.scrollbar_thumb
            };
            window.paint_quad(
                gpui::fill(thumb_bounds, color.opacity(opacity))
                    .corner_radii(px(THUMB_WIDTH / 2.0)),
            );
        }

        // Geometry the listeners need, captured by value.
        let start = axis.of(lane.origin);
        let lane_hit = move |position: Point<Pixels>| {
            // The corner belongs to the vertical bar.
            let along = axis == ScrollAxis::Vertical || position.x < lane.right();
            reach(
                axis.distance_from_edge(bounds, position),
                along && bounds.contains(&position),
            )
        };

        window.on_mouse_event({
            let state = state.clone();
            let hitbox = hitbox.clone();
            move |event: &ScrollEvent, phase, window, cx| {
                if phase.bubble()
                    && hitbox.should_handle_scroll(window)
                    && axis.of(event.delta.pixel_delta(px(1.))) != px(0.)
                {
                    state.borrow_mut().last_intent = Some(Instant::now());
                    cx.notify(view);
                }
            }
        });

        window.on_mouse_event({
            let state = state.clone();
            let handle = handle.clone();
            let hitbox = hitbox.clone();
            move |event: &MouseMoveEvent, phase, window, cx| {
                if !phase.capture() {
                    return;
                }
                let mut s = state.borrow_mut();
                if let Some(grab) = s.drag_grab {
                    let at = f32::from(axis.of(event.position) - start) - grab;
                    let new = offset_for_thumb_start(at, thumb.len, track, max);
                    handle.set_offset(axis.with(handle.offset(), px(-new)));
                    cx.notify(view);
                    return;
                }
                let before = (s.reach, s.thumb_hovered);
                let reach = if hitbox.is_hovered_at(event.position, window) {
                    lane_hit(event.position)
                } else {
                    Reach::default()
                };
                s.reach = reach;
                s.thumb_hovered =
                    reach.in_lane && thumb_bounds_hit(axis.of(event.position), start, thumb);
                if reach.near_edge || before.0.in_lane {
                    s.last_intent = Some(Instant::now());
                }
                if before != (s.reach, s.thumb_hovered) {
                    cx.notify(view);
                }
            }
        });

        window.on_mouse_event({
            let state = state.clone();
            let handle = handle.clone();
            let hitbox = hitbox.clone();
            move |event: &MouseDownEvent, phase, window, cx| {
                if !phase.capture()
                    || event.button != MouseButton::Left
                    || !hitbox.is_hovered(window)
                    || !lane_hit(event.position).in_lane
                {
                    return;
                }
                let mut s = state.borrow_mut();
                if s.opacity <= 0.0 {
                    return;
                }
                let pointer = f32::from(axis.of(event.position) - start);
                if thumb_bounds_hit(axis.of(event.position), start, thumb) {
                    handle.drag_started();
                    s.drag_grab = Some(pointer - thumb.start);
                } else {
                    let target = page_offset(offset, viewport, max, pointer, thumb);
                    handle.set_offset(axis.with(handle.offset(), px(-target)));
                    s.last_intent = Some(Instant::now());
                }
                cx.notify(view);
                cx.stop_propagation();
            }
        });

        window.on_mouse_event({
            let state = state.clone();
            let handle = handle.clone();
            move |_: &MouseUpEvent, phase, _, cx| {
                if !phase.capture() {
                    return;
                }
                let mut s = state.borrow_mut();
                if s.drag_grab.take().is_some() {
                    handle.drag_ended();
                    s.last_intent = Some(Instant::now());
                    cx.notify(view);
                }
            }
        });
    }
}

fn thumb_bounds_hit(y: Pixels, top: Pixels, thumb: Thumb) -> bool {
    let rel = f32::from(y - top);
    rel >= thumb.start && rel <= thumb.start + thumb.len
}

#[cfg(test)]
#[path = "tests/scrollbar.rs"]
mod tests;
