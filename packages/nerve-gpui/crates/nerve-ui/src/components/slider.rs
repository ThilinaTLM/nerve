//! `Slider`: a horizontal value control for the inside of a floating
//! media transport (volume, and the timeline of audio and video).
//!
//! Values are fractions in `0..=1`. Pressing the track jumps there, and the
//! pointer keeps control while it drags, even outside the track. Arrow keys
//! move by `step`, Page Up/Down by `page`, Home/End to the ends. The
//! timeline wants one seek per gesture, so with [`Slider::commit_on_release`]
//! `on_change` runs once when the pointer is released; otherwise it runs on
//! every move.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, CursorStyle, DispatchPhase, ElementId, Entity, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, canvas, div, prelude::FluentBuilder, px,
};

use crate::style::ControlSize;
use crate::theme::ActiveTheme;

type ChangeHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

const TRACK: f32 = 4.;
const TRACK_ACTIVE: f32 = 6.;
const THUMB: f32 = 12.;

struct SliderState {
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The value under the pointer while it is down.
    drag: Option<f32>,
    hover: bool,
}

fn fraction_at(bounds: Bounds<Pixels>, x: Pixels) -> f32 {
    let width = f32::from(bounds.size.width);
    if width <= 0. {
        return 0.;
    }
    ((f32::from(x - bounds.origin.x)) / width).clamp(0., 1.)
}

/// The value a key moves to, or `None` for keys the slider ignores.
pub fn slider_key_target(key: &str, value: f32, step: f32, page: f32) -> Option<f32> {
    let target = match key {
        "left" | "down" => value - step,
        "right" | "up" => value + step,
        "pagedown" => value - page,
        "pageup" => value + page,
        "home" => 0.,
        "end" => 1.,
        _ => return None,
    };
    Some(target.clamp(0., 1.))
}

#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    label: SharedString,
    value_text: Option<SharedString>,
    value: f32,
    /// Ranges (start, end) drawn under the value, such as what is buffered.
    ranges: Vec<(f32, f32)>,
    step: f32,
    page: f32,
    disabled: bool,
    commit_on_release: bool,
    on_change: Option<ChangeHandler>,
}

impl Slider {
    /// `label` is the accessible name ("Volume", "Seek").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, value: f32) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value_text: None,
            value: value.clamp(0., 1.),
            ranges: Vec::new(),
            step: 0.05,
            page: 0.1,
            disabled: false,
            commit_on_release: false,
            on_change: None,
        }
    }

    /// What assistive tech reads for the value ("0:12 of 0:42").
    pub fn value_text(mut self, text: impl Into<SharedString>) -> Self {
        self.value_text = Some(text.into());
        self
    }

    pub fn ranges(mut self, ranges: Vec<(f32, f32)>) -> Self {
        self.ranges = ranges;
        self
    }

    pub fn steps(mut self, step: f32, page: f32) -> Self {
        self.step = step;
        self.page = page;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Run `on_change` once, on release, instead of on every move.
    pub fn commit_on_release(mut self) -> Self {
        self.commit_on_release = true;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state: Entity<SliderState> =
            window.use_keyed_state(self.id.clone(), cx, |_, cx| SliderState {
                focus: cx.focus_handle().tab_stop(true),
                bounds: Rc::new(Cell::new(Bounds::default())),
                drag: None,
                hover: false,
            });
        let (focus, bounds, drag, hover) = {
            let s = state.read(cx);
            (s.focus.clone(), s.bounds.clone(), s.drag, s.hover)
        };
        let focused = focus.is_focused(window);
        let value = drag.unwrap_or(self.value);
        let c = cx.theme().colors.clone();
        let enabled = !self.disabled;
        let active = enabled && (hover || drag.is_some() || focused);
        let track_h = if active { TRACK_ACTIVE } else { TRACK };
        let on_change = self.on_change.clone();
        let commit = self.commit_on_release;

        // Pointer position while the button is down, anywhere in the window.
        let measure = {
            let state = state.clone();
            let bounds = bounds.clone();
            let on_change = on_change.clone();
            canvas(
                {
                    let bounds = bounds.clone();
                    move |b, _, _| bounds.set(b)
                },
                move |_, _, window, cx| {
                    if state.read(cx).drag.is_none() {
                        return;
                    }
                    let moving = state.clone();
                    let move_bounds = bounds.clone();
                    let move_change = on_change.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let v = fraction_at(move_bounds.get(), e.position.x);
                        moving.update(cx, |s, cx| {
                            s.drag = Some(v);
                            cx.notify();
                        });
                        if !commit && let Some(h) = &move_change {
                            h(v, window, cx);
                        }
                    });
                    let releasing = state.clone();
                    let up_bounds = bounds.clone();
                    let up_change = on_change.clone();
                    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let v = fraction_at(up_bounds.get(), e.position.x);
                        releasing.update(cx, |s, cx| {
                            s.drag = None;
                            cx.notify();
                        });
                        if commit && let Some(h) = &up_change {
                            h(v, window, cx);
                        }
                    });
                },
            )
            .absolute()
            .size_full()
        };

        let ranges = self.ranges.into_iter().map(|(start, end)| {
            let start = start.clamp(0., 1.);
            let end = end.clamp(start, 1.);
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(gpui::relative(start))
                .w(gpui::relative(end - start))
                .bg(c.border.default)
        });
        let track = div()
            .relative()
            .w_full()
            .h(px(track_h))
            .rounded_full()
            .overflow_hidden()
            .bg(c.element.active)
            .children(ranges)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(gpui::relative(value))
                    .bg(if enabled {
                        c.solid.accent
                    } else {
                        c.text.disabled
                    }),
            );
        let thumb = div()
            .absolute()
            .left(gpui::relative(value))
            .ml(px(-THUMB / 2.))
            .top(gpui::relative(0.5))
            .mt(px(-THUMB / 2.))
            .size(px(THUMB))
            .rounded_full()
            .bg(c.solid.accent)
            .border_1()
            .border_color(c.surface.elevated);

        let key_state = state.clone();
        let key_change = on_change.clone();
        let (step, page) = (self.step, self.page);
        let base = self.value;
        div()
            .id(self.id)
            .role(Role::Slider)
            .aria_label(self.label)
            .when_some(self.value_text, |el, text| el.aria_value(text))
            .relative()
            .flex_1()
            .min_w(px(40.))
            .h(ControlSize::Small.height())
            .flex()
            .items_center()
            .px(px(THUMB / 2.))
            .track_focus(&focus)
            .when(enabled, |el| el.cursor(CursorStyle::PointingHand))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(measure)
                    .child(div().w_full().child(track))
                    .when(active, |el| el.child(thumb)),
            )
            .when(enabled, |el| {
                el.on_hover({
                    let state = state.clone();
                    move |hovered, _, cx| {
                        state.update(cx, |s, cx| {
                            if s.hover != *hovered {
                                s.hover = *hovered;
                                cx.notify();
                            }
                        })
                    }
                })
                .on_mouse_down(MouseButton::Left, {
                    let state = state.clone();
                    let bounds = bounds.clone();
                    let on_change = on_change.clone();
                    move |e: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        let v = fraction_at(bounds.get(), e.position.x);
                        let focus = state.read(cx).focus.clone();
                        window.focus(&focus, cx);
                        state.update(cx, |s, cx| {
                            s.drag = Some(v);
                            cx.notify();
                        });
                        if !commit && let Some(h) = &on_change {
                            h(v, window, cx);
                        }
                    }
                })
                // A click can end before the next frame registered the
                // window-level release listener.
                .on_mouse_up(MouseButton::Left, {
                    let state = state.clone();
                    let bounds = bounds.clone();
                    let on_change = on_change.clone();
                    move |e: &MouseUpEvent, window, cx| {
                        if state.read(cx).drag.is_none() {
                            return;
                        }
                        let v = fraction_at(bounds.get(), e.position.x);
                        state.update(cx, |s, cx| {
                            s.drag = None;
                            cx.notify();
                        });
                        if commit && let Some(h) = &on_change {
                            h(v, window, cx);
                        }
                    }
                })
                .on_key_down(move |e: &KeyDownEvent, window, cx| {
                    let current = key_state.read(cx).drag.unwrap_or(base);
                    if let Some(v) = slider_key_target(&e.keystroke.key, current, step, page) {
                        cx.stop_propagation();
                        if let Some(h) = &key_change {
                            h(v, window, cx);
                        }
                    }
                })
            })
    }
}
