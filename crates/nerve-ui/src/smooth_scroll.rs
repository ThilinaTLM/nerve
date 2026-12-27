//! Smooth scrolling with a mouse wheel. gpui scrolls by a whole notch at once.
//! [`SmoothScroll`] takes the notches of its window before anything else sees
//! them and sends them on as fractions of a line, one per frame, so everything
//! that scrolls gets it. Trackpads and touch report pixels and pass through.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    App, InputEvent, IntoElement, Modifiers, MouseDownEvent, Pixels, Point, ScrollDelta,
    ScrollEvent, Styled, Window, canvas, point, px,
};

use crate::motion::Glide;

/// A rest shorter than this many lines is scrolled at once.
const EPSILON: f32 = 0.02;
/// The rest of a notch is dropped once the pointer is this far from where the
/// wheel turned, so it does not scroll something else.
const POINTER_SLACK: Pixels = px(24.);

#[derive(Default)]
struct State {
    x: Glide,
    y: Glide,
    /// The last notch.
    position: Point<Pixels>,
    modifiers: Modifiers,
}

impl State {
    fn stop(&mut self) {
        (self.x, self.y) = Default::default();
    }

    fn active(&self) -> bool {
        self.x.active() || self.y.active()
    }
}

/// The wheel of one window; keep it in the root view.
#[derive(Clone, Default)]
pub struct SmoothScroll {
    state: Rc<RefCell<State>>,
    /// A frame is already due to scroll on.
    scheduled: Rc<Cell<bool>>,
    /// The event being dispatched is one of ours.
    sending: Rc<Cell<bool>>,
}

impl SmoothScroll {
    /// Goes first in the root element: listeners run in paint order while an
    /// event is captured.
    pub fn layer(&self) -> impl IntoElement + use<> {
        let this = self.clone();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let press = this.clone();
                window.on_mouse_event(move |_: &MouseDownEvent, phase, _, _| {
                    if phase.capture() {
                        press.state.borrow_mut().stop();
                    }
                });
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase.capture() && !this.sending.get() && this.take(event, window, cx) {
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    /// Whether the event is scrolled smoothly instead of as it came.
    fn take(&self, event: &ScrollEvent, window: &Window, cx: &mut App) -> bool {
        let mut state = self.state.borrow_mut();
        let modifiers = event.modifiers;
        // With these the wheel zooms.
        let zooms = modifiers.control || modifiers.platform || modifiers.alt;
        let ScrollDelta::Lines(lines) = event.delta else {
            state.stop();
            return false;
        };
        if zooms || cx.reduce_motion() {
            state.stop();
            return false;
        }
        state.x.push(lines.x);
        state.y.push(lines.y);
        state.position = event.position;
        state.modifiers = modifiers;
        drop(state);
        if !self.scheduled.replace(true) {
            // Not from here: the window's listeners are in use until this
            // event is done.
            let this = self.clone();
            window.defer(cx, move |window, cx| this.advance(window, cx));
        }
        true
    }

    fn advance(&self, window: &mut Window, cx: &mut App) {
        self.scheduled.set(false);
        let position = window.mouse_position();
        let event = {
            let mut state = self.state.borrow_mut();
            let away = (position - state.position).magnitude() > f64::from(POINTER_SLACK);
            if away || window.modifiers() != state.modifiers {
                state.stop();
            }
            if !state.active() {
                return;
            }
            let now = cx.background_executor().now();
            let lines = point(state.x.step(now, EPSILON), state.y.step(now, EPSILON));
            ScrollEvent {
                // The pointer's place now: gpui takes it over from the event.
                position,
                delta: ScrollDelta::Lines(lines),
                modifiers: state.modifiers,
                ..Default::default()
            }
        };
        self.sending.set(true);
        window.dispatch_event(event.to_platform_input(), cx);
        self.sending.set(false);
        if self.state.borrow().active() && !self.scheduled.replace(true) {
            let this = self.clone();
            window.on_next_frame(move |window, cx| this.advance(window, cx));
        }
    }
}

#[cfg(test)]
#[path = "tests/smooth_scroll.rs"]
mod tests;
