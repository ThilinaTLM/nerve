//! Scrolling past the last line, so that the floating controls cover nothing. The list itself ends at
//! its last row and follows new output there; the room below is an extra
//! offset ([`LogScroll::beyond`]) by which the view draws the whole list
//! higher. So the output has no blank rows, following never shows the room by
//! itself, and a reader who scrolled into it keeps it while output arrives.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Bounds, DispatchPhase, FollowMode, HitboxBehavior, IntoElement, ListOffset, ListState, Pixels,
    Point, ScrollEvent, ScrollHandle, Styled, canvas, point, px,
};
use nerve_ui::components::ScrollableHandle;

/// A wheel line, as gpui's `list` scrolls it.
const WHEEL_LINE: Pixels = px(20.);

/// The list and the room below it as one scrollable thing.
#[derive(Clone)]
pub(super) struct LogScroll {
    list: ListState,
    /// How far past the end of the list the reader is; more than zero only
    /// while the list is at its end.
    beyond: Rc<Cell<Pixels>>,
    /// What the floating controls cover, from the bottom of the viewport.
    room: Rc<Cell<Pixels>>,
    /// On the way to the first line, while earlier output loads.
    seeking_start: Rc<Cell<bool>>,
    /// The room can be entered, not only left.
    enter: bool,
}

impl LogScroll {
    pub fn new(list: ListState) -> Self {
        Self {
            list,
            beyond: Rc::default(),
            room: Rc::default(),
            seeking_start: Rc::default(),
            enter: true,
        }
    }

    /// For dragging a selection, which must not scroll further into the
    /// room: there is nothing to select.
    pub fn within_reach(&self) -> Self {
        Self {
            enter: false,
            ..self.clone()
        }
    }

    pub fn seek_start(&self) {
        self.seeking_start.set(true);
    }

    pub fn stop_seeking(&self) {
        self.seeking_start.set(false);
    }

    /// Puts the list at its first row while seeking the start; `done` ends
    /// it there.
    pub fn hold_start(&self, done: bool) {
        if !self.seeking_start.get() {
            return;
        }
        self.beyond.set(px(0.));
        self.list.pause_following_tail();
        self.list.scroll_to(ListOffset {
            item_ix: 0,
            offset_in_item: px(0.),
        });
        if done {
            self.stop_seeking();
        }
    }

    pub fn beyond(&self) -> Pixels {
        self.beyond.get()
    }

    /// How far past its end the list can go. Lines that do not fill the
    /// viewport already have room below them.
    fn room(&self) -> Pixels {
        let viewport = self.list.viewport_bounds();
        let last = self.list.item_count().checked_sub(1);
        let free = last
            .and_then(|ix| self.list.bounds_for_item(ix))
            .map_or(px(0.), |row| (viewport.bottom() - row.bottom()).max(px(0.)));
        (self.room.get() - free).max(px(0.))
    }

    /// Before each layout: takes the size of the room. The offset fits it,
    /// and is gone once the list left its end.
    pub fn settle(&self, room: Pixels) {
        self.room.set(room);
        let room = if self.list.is_following_tail() {
            self.room()
        } else {
            px(0.)
        };
        self.beyond.set(self.beyond().min(room));
    }

    /// Scrolls by a wheel step (positive is up) where the room is involved;
    /// returns whether it did, else the step is the list's.
    pub(super) fn wheel(&self, delta: Pixels) -> bool {
        let beyond = self.beyond();
        if delta < px(0.) {
            if !self.list.is_following_tail() {
                return false;
            }
            let next = (beyond - delta).min(self.room());
            if next <= beyond {
                return false;
            }
            self.beyond.set(next);
            return true;
        }
        if beyond <= px(0.) || delta == px(0.) {
            return false;
        }
        let left = (beyond - delta).max(px(0.));
        self.beyond.set(left);
        // The rest of the step goes on into the list.
        self.list.scroll_by(-(delta - (beyond - left)));
        true
    }

    /// Takes the wheel steps that move through the room. `side_scroll` is
    /// the sideways scroll of lines that do not wrap.
    pub fn wheel_layer(&self, side_scroll: Option<ScrollHandle>) -> impl IntoElement {
        let scroll = self.clone();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                let view = window.current_view();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
                        return;
                    }
                    let delta = event.delta.pixel_delta(WHEEL_LINE);
                    if delta.y != px(0.) {
                        scroll.stop_seeking();
                    }
                    let handled = match &side_scroll {
                        // A sideways gesture must not leave the room.
                        Some(side) if delta.x.abs() > delta.y.abs() => {
                            let inside = scroll.beyond() > px(0.);
                            if inside {
                                let at = side.offset();
                                let x = (at.x + delta.x).clamp(-side.max_offset().x, px(0.));
                                side.set_offset(point(x, at.y));
                            }
                            inside
                        }
                        _ => scroll.wheel(delta.y),
                    };
                    if handled {
                        cx.stop_propagation();
                        cx.notify(view);
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
}

impl ScrollableHandle for LogScroll {
    fn offset(&self) -> Point<Pixels> {
        if self.list.is_following_tail() {
            let end = self.list.max_offset_for_scrollbar();
            return point(end.x, -(end.y + self.beyond()));
        }
        self.list.scroll_px_offset_for_scrollbar()
    }

    fn max_offset(&self) -> Point<Pixels> {
        let end = self.list.max_offset_for_scrollbar();
        let room = if self.enter {
            self.room()
        } else {
            self.beyond()
        };
        point(end.x, end.y + room)
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        self.stop_seeking();
        let past = -offset.y - self.list.max_offset_for_scrollbar().y;
        if past > px(0.) {
            if !self.list.is_following_tail() {
                self.list.set_follow_mode(FollowMode::Tail);
            }
            self.beyond.set(past.min(self.room()));
        } else {
            self.beyond.set(px(0.));
            self.list.set_offset_from_scrollbar(offset);
        }
    }

    /// Where the view shows the list, not where the room moved it.
    fn viewport(&self) -> Bounds<Pixels> {
        let mut bounds = self.list.viewport_bounds();
        bounds.origin.y += self.beyond();
        bounds
    }

    fn drag_started(&self) {
        self.list.scrollbar_drag_started();
    }

    fn drag_ended(&self) {
        self.list.scrollbar_drag_ended();
    }
}

#[cfg(test)]
#[path = "tests/scroll.rs"]
mod tests;
