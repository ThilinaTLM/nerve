use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Bounds, ElementId, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, Rems, RenderOnce, Styled, Window, anchored, deferred, div, point,
    prelude::FluentBuilder, px, rems,
};

use super::Divider;
use super::popover::step_within;
use crate::motion::{BAR_GROW, EMPHASIZED_OUT, Tween};
use crate::style::{ControlSize, h_flex, radius, v_flex};
use crate::theme::ActiveTheme;

type Dismiss = Rc<dyn Fn(&mut Window, &mut App)>;
type Content = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

struct BarState {
    /// Where the bar sits in its row, from the last prepaint.
    place: Rc<Cell<Option<Bounds<Pixels>>>>,
    focus: FocusHandle,
    was_open: Cell<bool>,
    grown: RefCell<Tween>,
    height: RefCell<Tween>,
}

/// A flat bar of segments at the right end of a row that grows up and to the
/// left into a raised panel, with the bar as its last line: one surface
/// instead of a trigger and a popover. The row keeps the closed bar's space,
/// so nothing around it moves.
///
/// The owner keeps the open state. Opening focuses the panel's first control,
/// Up and Down move between its controls, Escape and a click outside call
/// `on_dismiss`.
#[derive(IntoElement)]
pub struct ExpandingBar {
    id: ElementId,
    segments: Vec<AnyElement>,
    open: bool,
    width: Rems,
    content_height: Rems,
    content: Option<Content>,
    on_dismiss: Option<Dismiss>,
}

impl ExpandingBar {
    /// The bar's height while closed, that of the small buttons beside it.
    pub const CLOSED: ControlSize = ControlSize::Small;
    const OPEN: ControlSize = ControlSize::Large;

    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            segments: Vec::new(),
            open: false,
            width: rems(22.),
            content_height: rems(0.),
            content: None,
            on_dismiss: None,
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// The open panel's width.
    pub fn width(mut self, width: Rems) -> Self {
        self.width = width;
        self
    }

    /// What shows above the bar and its height. Pass it while closing too;
    /// it is built only while some of it is visible.
    pub fn content(
        mut self,
        height: Rems,
        content: impl FnOnce(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.content_height = height;
        self.content = Some(Box::new(content));
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

/// The bar's segments; they fill its height (`h_full`).
impl ParentElement for ExpandingBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.segments.extend(elements);
    }
}

impl RenderOnce for ExpandingBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window
            .use_keyed_state(self.id, cx, |_, cx| {
                Rc::new(BarState {
                    place: Rc::default(),
                    focus: cx.focus_handle(),
                    was_open: Cell::new(false),
                    grown: RefCell::new(Tween::at(0.)),
                    height: RefCell::new(Tween::at(0.)),
                })
            })
            .read(cx)
            .clone();
        let (now, still) = (cx.background_executor().now(), cx.reduce_motion());
        let ease = |tween: &RefCell<Tween>, target: f32| {
            let frame = tween
                .borrow_mut()
                .frame(now, target, BAR_GROW, EMPHASIZED_OUT, still);
            if frame.animating {
                window.request_animation_frame();
            }
            frame.value
        };
        let grown = ease(&state.grown, if self.open { 1. } else { 0. });
        let height = ease(
            &state.height,
            if self.open { self.content_height.0 } else { 0. },
        );
        if self.open != state.was_open.replace(self.open) && self.open {
            let focus = state.focus.clone();
            window.defer(cx, move |window, cx| {
                window.focus(&focus, cx);
                step_within(&focus, true, window, cx);
            });
        }

        let c = cx.theme().colors.clone();
        let closed = Self::CLOSED.height().0;
        let bar = h_flex()
            .h(rems(closed + (Self::OPEN.height().0 - closed) * grown))
            .rounded(radius::MD)
            .overflow_hidden()
            .bg(c.element.background.opacity(1. - grown))
            .children(self.segments);

        let place = state.place.clone();
        let slot = div()
            .flex_none()
            .on_children_prepainted(move |bounds, _, _| place.set(bounds.first().copied()));
        let placed = state.place.get();
        let Some(place) = placed.filter(|_| self.open || grown > 0.) else {
            return slot.child(bar);
        };

        let content = self.content.map(|content| content(window, cx));
        let dismiss = self.on_dismiss.clone();
        let escape = self.on_dismiss;
        let open = self.open;
        let focus = state.focus.clone();
        let panel = v_flex()
            .track_focus(&state.focus)
            .key_context(super::modal::POPOVER_KEY_CONTEXT)
            .min_w(rems(self.width.0 * grown))
            .rounded(radius::LG)
            .border_1()
            .border_color(c.border.default.opacity(grown))
            .bg(c.surface.elevated.opacity(grown))
            .when(grown > 0.5, |el| el.shadow_sm())
            .overflow_hidden()
            .occlude()
            .when(open, |el| {
                el.on_mouse_down_out(move |_, window, cx| {
                    if let Some(dismiss) = &dismiss {
                        dismiss(window, cx);
                    }
                })
            })
            .on_action(move |_: &super::modal::Cancel, window, cx| {
                if let Some(escape) = &escape {
                    escape(window, cx);
                }
            })
            .on_key_down(move |event, window, cx| {
                let forward = match event.keystroke.key.as_str() {
                    _ if event.keystroke.modifiers.modified() => return,
                    "down" => true,
                    "up" => false,
                    _ => return,
                };
                step_within(&focus, forward, window, cx);
                cx.stop_propagation();
            })
            .child(
                // The content keeps its size and is uncovered from the bar up.
                div()
                    .relative()
                    .h(rems(height))
                    .overflow_hidden()
                    .opacity(grown)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .w(self.width - rems(0.125))
                            .h(self.content_height)
                            .children(content),
                    ),
            )
            .child(div().opacity(grown).child(Divider::horizontal()))
            .child(bar);
        // The panel's border is clear while it is closed, so it starts outside
        // the bar's place and ends inside it.
        let outset = px(1. - grown);
        slot.child(div().w(place.size.width).h(place.size.height))
            .child(
                deferred(
                    anchored()
                        .anchor(Anchor::BottomRight)
                        .attach(place, Anchor::BottomRight)
                        .offset(point(outset, outset))
                        .child(panel),
                )
                .with_priority(1),
            )
    }
}
