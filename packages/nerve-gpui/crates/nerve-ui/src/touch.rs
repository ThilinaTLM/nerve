//! Touch gestures shared by every view. A long press stands in for the right
//! mouse button: [`MenuGesture::on_menu_gesture`] opens a menu from either, so
//! no view handles touch by itself.

use std::rc::Rc;

use gpui::{
    App, DispatchPhase, HitboxBehavior, InteractiveElement, IntoElement, LongPressEvent,
    MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Styled, TouchPhase, Window, canvas,
};

/// Reports long presses to the element it is a child of. `hovered` tells
/// whether the press is on that element; moves and the end of a press are
/// reported wherever the finger is, so the handler remembers whether the press
/// is its own. Add it before the other children: theirs are asked first.
///
/// To take a press, the handler calls [`claim`] when it starts.
pub fn long_press_area(
    handler: impl Fn(&LongPressEvent, bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    handler(event, hitbox.is_hovered(window), window, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// Keeps the press: it neither scrolls nor taps, and no element around the
/// caller (nor its tooltip) sees it.
pub fn claim(window: &mut Window, cx: &mut App) {
    window.prevent_default();
    cx.stop_propagation();
}

pub trait MenuGesture: InteractiveElement + ParentElement + Sized {
    /// Runs `handler` with the pointer's position on a right-click or a long
    /// press. Call it before adding children, so that a child's own menu is
    /// asked first; that child's handler stops the propagation of a
    /// right-click, as with `on_mouse_down`.
    fn on_menu_gesture(
        self,
        handler: impl Fn(&Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.menu_gesture(true, handler)
    }

    /// Like [`Self::on_menu_gesture`], for a note the enclosing element's own
    /// menu handler reads: the long press goes on to that one.
    fn before_menu_gesture(
        self,
        handler: impl Fn(&Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.menu_gesture(false, handler)
    }

    #[doc(hidden)]
    fn menu_gesture(
        self,
        claims: bool,
        handler: impl Fn(&Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        let handler = Rc::new(handler);
        let on_press = handler.clone();
        self.on_mouse_down(
            MouseButton::Right,
            move |event: &MouseDownEvent, window, cx| handler(&event.position, window, cx),
        )
        .child(long_press_area(move |event, hovered, window, cx| {
            if event.phase == TouchPhase::Started && hovered {
                on_press(&event.position, window, cx);
                if claims {
                    claim(window, cx);
                }
            }
        }))
    }
}

impl<T: InteractiveElement + ParentElement> MenuGesture for T {}

#[cfg(test)]
#[path = "tests/touch.rs"]
mod tests;
