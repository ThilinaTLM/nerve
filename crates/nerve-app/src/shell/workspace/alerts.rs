//! What the window tells [`Delivery`]: focus and input, so it knows whether
//! the user is here; and what a clicked notification asks of the window.

use gpui::{
    App, Context, IntoElement, MouseDownEvent, MouseMoveEvent, ScrollEvent, Styled, Window, canvas,
};

use super::Workspace;
use crate::attention::Clicked;

impl Workspace {
    pub(super) fn watch_user(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let delivery = self.hub.read(cx).delivery.clone();
        let focused = window.is_window_active();
        delivery.update(cx, |d, cx| d.set_focused(focused, cx));
        cx.observe_window_activation(window, |this, window, cx| {
            let focused = window.is_window_active();
            let delivery = this.hub.read(cx).delivery.clone();
            delivery.update(cx, |d, cx| d.set_focused(focused, cx));
            if focused {
                // Back on an already open conversation counts as seeing it.
                this.hub.update(cx, |hub, cx| hub.mark_active_seen(cx));
            }
        })
        .detach();
        let this = cx.weak_entity();
        let own = window.window_handle();
        cx.intercept_keystrokes(move |_, window, cx| {
            if window.window_handle() == own {
                let _ = this.update(cx, |this, cx| this.used(cx));
            }
        })
        .detach();
        cx.subscribe_in(
            &delivery,
            window,
            |this, _, clicked: &Clicked, window, cx| {
                if let Some((root, target)) = clicked.open.clone() {
                    this.hub
                        .update(cx, |hub, cx| hub.open_notification(root, target, cx));
                }
                window.activate_window();
                cx.activate(true);
            },
        )
        .detach();
    }

    /// A key or click: the user is here and sees what is on screen.
    fn used(&mut self, cx: &mut Context<Self>) {
        let delivery = self.hub.read(cx).delivery.clone();
        delivery.update(cx, |d, cx| d.input(cx));
        self.hub.update(cx, |hub, cx| hub.mark_active_seen(cx));
    }

    /// Watches every pointer event of the window, whatever it lands on.
    pub(super) fn input_probe(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |_, _, window, _: &mut App| {
                let press = this.clone();
                window.on_mouse_event(move |_: &MouseDownEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = press.update(cx, |this, cx| this.used(cx));
                    }
                });
                let moved = this.clone();
                window.on_mouse_event(move |_: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = moved.update(cx, |this, cx| {
                            let delivery = this.hub.read(cx).delivery.clone();
                            delivery.update(cx, |d, cx| d.input(cx));
                        });
                    }
                });
                window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = this.update(cx, |this, cx| {
                            let delivery = this.hub.read(cx).delivery.clone();
                            delivery.update(cx, |d, cx| d.input(cx));
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }
}
