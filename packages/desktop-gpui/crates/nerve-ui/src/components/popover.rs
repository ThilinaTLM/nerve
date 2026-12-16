use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Bounds, ElementId, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, RenderOnce, Styled, Window, anchored, deferred, div, point,
    prelude::FluentBuilder, rems,
};

use crate::style::{Elevation, StyledExt};

type DismissHandler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Where a [`Popover`] opens relative to its trigger. It flips to the other
/// side when it does not fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PopoverPlacement {
    /// Above the trigger, left edges aligned (composer toolbars).
    #[default]
    AboveStart,
    /// Above the trigger, right edges aligned.
    AboveEnd,
    /// Below the trigger, left edges aligned (title bar, headers).
    BelowStart,
    /// Below the trigger, right edges aligned.
    BelowEnd,
}

impl PopoverPlacement {
    /// (popover corner, trigger corner, vertical direction of the gap).
    fn corners(self) -> (Anchor, Anchor, f32) {
        match self {
            PopoverPlacement::AboveStart => (Anchor::BottomLeft, Anchor::TopLeft, -1.),
            PopoverPlacement::AboveEnd => (Anchor::BottomRight, Anchor::TopRight, -1.),
            PopoverPlacement::BelowStart => (Anchor::TopLeft, Anchor::BottomLeft, 1.),
            PopoverPlacement::BelowEnd => (Anchor::TopRight, Anchor::BottomRight, 1.),
        }
    }
}

/// A trigger with a floating panel anchored to it: elevated surface, border
/// and shadow; closes on Escape and on a click outside (`on_dismiss`). The
/// owner keeps the open state, passes `content` only while open, focuses the
/// content when it opens and returns focus when it closes.
///
/// A click on the trigger itself does not dismiss, so the trigger's own
/// click handler can toggle the popover.
#[derive(IntoElement)]
pub struct Popover {
    id: ElementId,
    trigger: AnyElement,
    content: Option<AnyElement>,
    placement: PopoverPlacement,
    on_dismiss: Option<DismissHandler>,
}

impl Popover {
    pub fn new(id: impl Into<ElementId>, trigger: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            trigger: trigger.into_any_element(),
            content: None,
            placement: PopoverPlacement::default(),
            on_dismiss: None,
        }
    }

    pub fn placement(mut self, placement: PopoverPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// The panel's content; the popover is open while it is set.
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// Escape or a click outside the panel and the trigger.
    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Popover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // The trigger's bounds from the last prepaint: the panel attaches to
        // them, and clicks inside them are left to the trigger.
        let trigger_bounds = window
            .use_keyed_state(self.id.clone(), cx, |_, _| {
                Rc::new(Cell::new(None::<Bounds<Pixels>>))
            })
            .read(cx)
            .clone();
        let (anchor, corner, direction) = self.placement.corners();
        let gap = rems(0.25).to_pixels(window.rem_size()) * direction;
        let record = trigger_bounds.clone();

        let panel = self.content.map(|content| {
            let dismiss = self.on_dismiss.clone();
            let escape = self.on_dismiss.clone();
            let surface = div()
                .elevation(Elevation::Elevated, cx)
                .overflow_hidden()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(move |event, window, cx| {
                    let on_trigger = trigger_bounds
                        .get()
                        .is_some_and(|bounds| bounds.contains(&event.position));
                    if !on_trigger && let Some(dismiss) = &dismiss {
                        dismiss(window, cx);
                    }
                })
                .on_key_down(move |event, window, cx| {
                    if event.keystroke.key == "escape"
                        && let Some(escape) = &escape
                    {
                        cx.stop_propagation();
                        escape(window, cx);
                    }
                })
                .child(content);
            let mut panel = anchored().anchor(anchor).offset(point(Pixels::ZERO, gap));
            if let Some(bounds) = record.get() {
                panel = panel.attach(bounds, corner);
            }
            deferred(panel.child(surface)).with_priority(1)
        });

        div()
            .relative()
            .flex_none()
            .on_children_prepainted(move |bounds, _, _| record.set(bounds.first().copied()))
            .child(self.trigger)
            .when_some(panel, |el, panel| el.child(panel))
    }
}
