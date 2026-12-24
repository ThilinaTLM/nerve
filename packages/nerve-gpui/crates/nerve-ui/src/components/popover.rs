use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Bounds, Edges, ElementId, FocusHandle, InteractiveElement,
    IntoElement, MouseButton, ParentElement, PathBuilder, Pixels, RenderOnce, Styled, Window,
    anchored, canvas, deferred, div, point, prelude::FluentBuilder, px, rems,
};

use crate::style::{Elevation, StyledExt};
use crate::theme::ActiveTheme;

struct PopoverState {
    /// The trigger's bounds from the last prepaint.
    trigger: Rc<Cell<Option<Bounds<Pixels>>>>,
    focus: FocusHandle,
    open: Cell<bool>,
    restore: RefCell<Option<FocusHandle>>,
}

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

    fn above(self) -> bool {
        matches!(
            self,
            PopoverPlacement::AboveStart | PopoverPlacement::AboveEnd
        )
    }
}

/// Distance between the trigger and the panel: 4px, or 12px with an arrow
/// (the arrow sits in the gap).
const GAP: f32 = 0.25;
const ARROW_GAP: f32 = 0.75;
/// The arrow's size in rem (16×8px).
const ARROW_WIDTH: f32 = 1.;
const ARROW_HEIGHT: f32 = 0.5;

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
    arrow: bool,
    list_navigation: bool,
    shrink: bool,
    on_dismiss: Option<DismissHandler>,
}

impl Popover {
    pub fn new(id: impl Into<ElementId>, trigger: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            trigger: trigger.into_any_element(),
            content: None,
            placement: PopoverPlacement::default(),
            arrow: false,
            list_navigation: false,
            shrink: false,
            on_dismiss: None,
        }
    }

    /// For panels that are lists of controls: opening focuses the first
    /// control, and Up/Down move focus between the controls without
    /// leaving the panel.
    pub fn list_navigation(mut self) -> Self {
        self.list_navigation = true;
        self
    }

    /// Lets the trigger get narrower than its content when space is short.
    pub fn shrink(mut self) -> Self {
        self.shrink = true;
        self
    }

    pub fn placement(mut self, placement: PopoverPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// An arrow from the panel to the centre of its trigger (toolbar
    /// popovers). The panel then never flips to the other side; it shifts to
    /// stay in the window instead.
    pub fn arrow(mut self, arrow: bool) -> Self {
        self.arrow = arrow;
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
        let state = window
            .use_keyed_state(self.id.clone(), cx, |_, cx| {
                Rc::new(PopoverState {
                    trigger: Rc::new(Cell::new(None)),
                    focus: cx.focus_handle(),
                    open: Cell::new(false),
                    restore: RefCell::new(None),
                })
            })
            .read(cx)
            .clone();
        let trigger_bounds = state.trigger.clone();
        let focus = state.focus.clone();
        // Opening moves focus into the panel (unless its content already
        // took it, like a picker's search), so Escape reaches it; closing
        // gives focus back if it was still in the panel.
        let is_open = self.content.is_some();
        if is_open != state.open.replace(is_open) {
            if is_open {
                *state.restore.borrow_mut() = window.focused(cx);
                let focus = focus.clone();
                let list = self.list_navigation;
                window.defer(cx, move |window, cx| {
                    if !focus.contains_focused(window, cx) {
                        window.focus(&focus, cx);
                        if list {
                            step_within(&focus, true, window, cx);
                        }
                    }
                });
            } else if let Some(restore) = state.restore.take() {
                let focus = focus.clone();
                window.defer(cx, move |window, cx| {
                    if window.focused(cx).is_none_or(|f| f == focus) {
                        window.focus(&restore, cx);
                    }
                });
            }
        }
        let phone = crate::phone::is_phone(window);
        let sheet_id = self.id.clone();
        let (anchor, corner, direction) = self.placement.corners();
        let rem = window.rem_size();
        let gap = rems(if self.arrow { ARROW_GAP } else { GAP }).to_pixels(rem) * direction;
        let record = trigger_bounds.clone();
        let above = self.placement.above();
        let arrow = (self.arrow && !phone && self.content.is_some())
            .then(|| record.get())
            .flatten()
            .map(|bounds| {
                let height = rems(ARROW_HEIGHT).to_pixels(rem);
                // The arrow overlaps the panel's border by 1px to hide it.
                let offset = (rems(ARROW_GAP).to_pixels(rem) - height + px(1.)) * direction;
                let (arrow_anchor, arrow_corner) = if above {
                    (Anchor::BottomCenter, Anchor::TopCenter)
                } else {
                    (Anchor::TopCenter, Anchor::BottomCenter)
                };
                deferred(
                    anchored()
                        .anchor(arrow_anchor)
                        .attach(bounds, arrow_corner)
                        .offset(point(Pixels::ZERO, offset))
                        .child(Arrow::render(above, cx)),
                )
                .with_priority(2)
            });

        let panel = self.content.map(|content| {
            let dismiss = self.on_dismiss.clone();
            let escape = self.on_dismiss.clone();
            let on_scrim = self.on_dismiss.clone();
            let surface = div()
                .track_focus(&focus)
                // A sheet draws, clips and scrolls its content itself; these
                // would keep it from scrolling.
                .when(!phone, |el| {
                    el.elevation(Elevation::Elevated, cx)
                        .overflow_hidden()
                        .occlude()
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(move |event, window, cx| {
                    // A sheet closes by its scrim.
                    if phone {
                        return;
                    }
                    let on_trigger = trigger_bounds
                        .get()
                        .is_some_and(|bounds| bounds.contains(&event.position));
                    // A field's editing menu may reach past the panel.
                    let on_menu = crate::text_area::menu_contains(event.position);
                    if !on_trigger
                        && !on_menu
                        && let Some(dismiss) = &dismiss
                    {
                        dismiss(window, cx);
                    }
                })
                .when(self.list_navigation, |el| {
                    let focus = focus.clone();
                    el.on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                        let forward = match event.keystroke.key.as_str() {
                            _ if event.keystroke.modifiers.modified() => return,
                            "down" => true,
                            "up" => false,
                            _ => return,
                        };
                        step_within(&focus, forward, window, cx);
                        cx.stop_propagation();
                    })
                })
                .key_context(super::modal::POPOVER_KEY_CONTEXT)
                .on_action(move |_: &super::modal::Cancel, window, cx| {
                    if let Some(escape) = &escape {
                        escape(window, cx);
                    }
                })
                .child(content);
            if phone {
                let close = move |window: &mut Window, cx: &mut App| {
                    if let Some(dismiss) = &on_scrim {
                        dismiss(window, cx);
                    }
                };
                return crate::phone::floating_sheet(sheet_id, None, surface, close, window, cx);
            }
            let mut panel = anchored().anchor(anchor).offset(point(Pixels::ZERO, gap));
            if self.arrow {
                panel = panel.snap_to_window_with_margin(Edges::all(px(8.)));
            }
            if let Some(bounds) = record.get() {
                panel = panel.attach(bounds, corner);
            }
            deferred(panel.child(surface))
                .with_priority(1)
                .into_any_element()
        });

        div()
            .relative()
            .map(|el| {
                if self.shrink {
                    el.flex().min_w_0().flex_initial()
                } else {
                    el.flex_none()
                }
            })
            .on_children_prepainted(move |bounds, _, _| record.set(bounds.first().copied()))
            .child(self.trigger)
            .when_some(panel, |el, panel| el.child(panel))
            .when_some(arrow, |el, arrow| el.child(arrow))
    }
}

/// Moves focus to the next (or previous) tab stop if it is inside the panel
/// with `focus`; otherwise focus stays where it was.
pub(super) fn step_within(focus: &FocusHandle, forward: bool, window: &mut Window, cx: &mut App) {
    let Some(before) = window.focused(cx) else {
        return;
    };
    if forward {
        window.focus_next(cx);
    } else {
        window.focus_prev(cx);
    }
    let inside = window
        .focused(cx)
        .is_some_and(|now| now != *focus && focus.contains_focused(window, cx));
    if !inside {
        window.focus(&before, cx);
    }
}

/// The popover's arrow: a triangle in the panel's surface with its two
/// outer edges in the border colour.
struct Arrow;

impl Arrow {
    fn render(pointing_down: bool, cx: &App) -> impl IntoElement {
        let c = &cx.theme().colors;
        let (fill, border) = (c.surface.elevated, c.border.default);
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let o = bounds.origin;
                let (w, h) = (bounds.size.width, bounds.size.height);
                // Base on the panel side, tip towards the trigger.
                let (base_y, tip_y) = if pointing_down {
                    (o.y, o.y + h)
                } else {
                    (o.y + h, o.y)
                };
                let left = point(o.x, base_y);
                let right = point(o.x + w, base_y);
                let tip = point(o.x + w / 2., tip_y);
                let mut shape = PathBuilder::fill();
                shape.add_polygon(&[left, tip, right], true);
                if let Ok(path) = shape.build() {
                    window.paint_path(path, fill);
                }
                let mut edge = PathBuilder::stroke(px(1.));
                edge.add_polygon(&[left, tip, right], false);
                if let Ok(path) = edge.build() {
                    window.paint_path(path, border);
                }
            },
        )
        .w(rems(ARROW_WIDTH))
        .h(rems(ARROW_HEIGHT))
    }
}
