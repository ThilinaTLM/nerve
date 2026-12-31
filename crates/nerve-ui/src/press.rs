//! What a finger sees when it lands on something. GPUI turns a tap into a click
//! only when the finger lifts, so `active` styles never show on a touchscreen;
//! here the feedback starts with the touch and ends when it becomes a scroll.

use std::cell::Cell;
use std::time::Duration;

use gpui::{
    App, Background, Bounds, Context, DispatchPhase, Entity, Hitbox, HitboxBehavior, Hsla,
    IntoElement, LongPressEvent, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, ScrollEvent,
    Styled, TouchDragEvent, TouchPhase, Window, canvas, fill, px, quad,
};
use web_time::Instant;

use crate::theme::ActiveTheme;

const FADE_IN: Duration = Duration::from_millis(70);
const FADE_OUT: Duration = Duration::from_millis(220);
/// A touch that the platform cancels ends without an event.
const LONGEST: Duration = Duration::from_millis(1500);
/// How far a card's edges move in, on every side.
const SHRINK: Pixels = px(2.);
/// How much of the text's colour covers what is pressed.
const TINT: f32 = 0.09;

thread_local! {
    /// A child already shows this touch.
    static TAKEN: Cell<bool> = const { Cell::new(false) };
}

/// Something that is on or off and changes gradually, from 0 to 1. It can turn
/// back halfway.
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    on: bool,
    /// The level when `on` last changed, and when that was.
    from: f32,
    since: Instant,
    times: (Duration, Duration),
}

impl Fade {
    /// `fade_in` and `fade_out` are how long the change takes.
    pub fn new(on: bool, fade_in: Duration, fade_out: Duration, now: Instant) -> Self {
        Self {
            on,
            from: if on { 1. } else { 0. },
            since: now,
            times: (fade_in, fade_out),
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Returns whether this changed anything.
    pub fn set(&mut self, on: bool, now: Instant) -> bool {
        if self.on == on {
            return false;
        }
        self.from = self.at(now);
        self.since = now;
        self.on = on;
        true
    }

    fn at(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.since).as_secs_f32();
        let (to, time) = match self.on {
            true => (1., self.times.0),
            false => (0., self.times.1),
        };
        self.from + (to - self.from) * (elapsed / time.as_secs_f32()).min(1.)
    }

    /// The level to draw. Asks for another frame while it changes.
    pub fn level(&self, window: &Window, cx: &App) -> f32 {
        let end = if self.on { 1. } else { 0. };
        if cx.reduce_motion() {
            return end;
        }
        let level = self.at(cx.background_executor().now());
        if level != end {
            window.request_animation_frame();
        }
        level
    }
}

struct Press {
    fade: Fade,
    touches: usize,
}

impl Press {
    fn set(&mut self, down: bool, cx: &mut Context<Self>) {
        if !self.fade.set(down, cx.background_executor().now()) {
            return;
        }
        if down {
            self.touches += 1;
            let touch = self.touches;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LONGEST).await;
                let _ = this.update(cx, |this, cx| {
                    if this.touches == touch {
                        this.set(false, cx);
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }
}

/// The colours of a card drawn by [`press_card`].
#[derive(Clone, Copy)]
pub struct CardColors {
    pub background: Hsla,
    pub border: Hsla,
}

/// Darkens or lightens the control it is a child of while a finger is on it.
/// Add it before the other children, which then stay on top, and give the
/// control an id and `relative()`.
pub fn press_tint(radius: Pixels) -> impl IntoElement {
    press_area(move |level, bounds, window, cx| {
        if level > 0. {
            let tint = cx.theme().colors.text.default.opacity(TINT * level);
            window.paint_quad(fill(bounds, tint).corner_radii(radius));
        }
    })
}

/// The background and border of a card, which draws in a little while a finger
/// is on it; what is on the card stays in place. Used like [`press_tint`].
pub fn press_card(colors: CardColors, radius: Pixels) -> impl IntoElement {
    press_area(move |level, bounds, window, cx| {
        let tint = cx.theme().colors.text.default.opacity(TINT * level);
        window.paint_quad(quad(
            bounds.inset(SHRINK * level),
            radius,
            Background::from(colors.background.blend(tint)),
            px(1.),
            colors.border,
            Default::default(),
        ));
    })
}

fn press_area(
    paint: impl Fn(f32, Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            let state = window.use_keyed_state("press", cx, |_, cx| Press {
                fade: Fade::new(false, FADE_IN, FADE_OUT, cx.background_executor().now()),
                touches: 0,
            });
            let level = state.read(cx).fade.level(window, cx);
            paint(level, bounds, window, cx);
            listen(state, hitbox, window);
        },
    )
    .absolute()
    .inset_0()
}

fn listen(state: Entity<Press>, hitbox: Hitbox, window: &mut Window) {
    let land = {
        let state = state.clone();
        move |phase, window: &mut Window, cx: &mut App| {
            // Every element hears the capture phase before any hears the
            // bubble phase, in which the innermost comes first.
            if phase == DispatchPhase::Capture {
                TAKEN.set(false);
            } else if hitbox.is_hovered(window) && !TAKEN.replace(true) {
                state.update(cx, |press, cx| press.set(true, cx));
            }
        }
    };
    let lift = move |phase, cx: &mut App| {
        if phase == DispatchPhase::Capture && state.read(cx).fade.is_on() {
            state.update(cx, |press, cx| press.set(false, cx));
        }
    };
    window.on_mouse_event({
        let (land, lift) = (land.clone(), lift.clone());
        move |event: &TouchDragEvent, phase, window, cx| match event.phase {
            TouchPhase::Started => land(phase, window, cx),
            _ => lift(phase, cx),
        }
    });
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if event.button == MouseButton::Left {
            land(phase, window, cx)
        }
    });
    window.on_mouse_event({
        let lift = lift.clone();
        move |_: &MouseUpEvent, phase, _, cx| lift(phase, cx)
    });
    window.on_mouse_event({
        let lift = lift.clone();
        move |_: &ScrollEvent, phase, _, cx| lift(phase, cx)
    });
    window.on_mouse_event(move |event: &LongPressEvent, phase, _, cx| {
        if matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            lift(phase, cx)
        }
    });
}

#[cfg(test)]
#[path = "tests/press.rs"]
mod tests;
