//! [`PointerLayer`]: reports the mouse to the selection's owner through
//! window-level listeners, so a drag that leaves the layer keeps working.
//! The listeners run in the capture phase and never stop a press, so links,
//! buttons and context menus below it behave as before. The owner decides
//! whether to consume a move or release (a drag ends without a click).

use std::rc::Rc;

use super::host::Host;
use crate::touch::claim;
use gpui::{
    AnyElement, App, Bounds, DispatchPhase, Element, ElementId, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, IntoElement, LayoutId, LongPressEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window,
};

/// What the layer reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pointer {
    /// A left press on the layer (not under an overlay).
    Down {
        position: Point<Pixels>,
        clicks: usize,
        shift: bool,
    },
    /// The mouse moved, anywhere in the window. `pressed`: the left button
    /// is held.
    Move {
        position: Point<Pixels>,
        pressed: bool,
    },
    /// The left button was released, anywhere in the window.
    Up { position: Point<Pixels> },
}

/// Returns whether the event is consumed (no other listener sees it).
pub type PointerHandler = Rc<dyn Fn(Pointer, &mut Window, &mut App) -> bool>;

/// Whether the long press is taken from everything else. The flag tells
/// whether it is on the layer.
pub type LongPressHandler = Rc<dyn Fn(&LongPressEvent, bool, &mut Window, &mut App) -> bool>;

pub struct PointerLayer {
    child: AnyElement,
    handler: PointerHandler,
    host: Option<Rc<Host>>,
    long_press: Option<LongPressHandler>,
}

impl PointerLayer {
    pub fn new(child: impl IntoElement, handler: PointerHandler) -> Self {
        Self {
            child: child.into_any_element(),
            handler,
            host: None,
            long_press: None,
        }
    }

    /// Starts each frame's registry of selectable texts when the layer
    /// paints, before its child does.
    pub fn host(mut self, host: Rc<Host>) -> Self {
        self.host = Some(host);
        self
    }

    /// Asked about every long press before anything on the layer is.
    pub fn long_press(mut self, handler: LongPressHandler) -> Self {
        self.long_press = Some(handler);
        self
    }
}

impl Element for PointerLayer {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        // Before the children's hitboxes: a normal hitbox is hovered unless an
        // overlay in front blocks it.
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.child.prepaint(window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(host) = &self.host {
            host.begin_frame();
        }
        let (handler, hitbox) = (self.handler.clone(), hitbox.clone());
        let touch_hitbox = hitbox.clone();
        window.on_mouse_event({
            let handler = handler.clone();
            move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && event.button == MouseButton::Left
                    && hitbox.is_hovered(window)
                {
                    let pointer = Pointer::Down {
                        position: event.position,
                        clicks: event.click_count,
                        shift: event.modifiers.shift,
                    };
                    if handler(pointer, window, cx) {
                        cx.stop_propagation();
                    }
                }
            }
        });
        window.on_mouse_event({
            let handler = handler.clone();
            move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    let pointer = Pointer::Move {
                        position: event.position,
                        pressed: event.pressed_button == Some(MouseButton::Left),
                    };
                    if handler(pointer, window, cx) {
                        cx.stop_propagation();
                    }
                }
            }
        });
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture
                && event.button == MouseButton::Left
                && handler(
                    Pointer::Up {
                        position: event.position,
                    },
                    window,
                    cx,
                )
            {
                cx.stop_propagation();
            }
        });
        if let Some(handler) = self.long_press.clone() {
            window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && handler(event, touch_hitbox.is_hovered(window), window, cx)
                {
                    claim(window, cx);
                }
            });
        }
        self.child.paint(window, cx);
    }
}
