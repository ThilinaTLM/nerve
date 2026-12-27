//! Pointer gestures for selecting: a press becomes a drag only after it moves
//! a few pixels, so a click still reaches links and buttons; dragging near an
//! edge scrolls.

use gpui::{Pixels, Point};

/// How far a press moves before it is a drag.
pub const DRAG_THRESHOLD: f32 = 4.;

/// Width of the strip at each edge of the viewport where a drag scrolls.
const EDGE_ZONE: f32 = 32.;
/// Scroll speed in pixels per second at the zone's inner edge, and at
/// `EDGE_ZONE * 2` past it (or beyond the viewport).
const EDGE_SLOW: f32 = 120.;
const EDGE_FAST: f32 = 1400.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    /// No press, or it has not moved far enough.
    Ignored,
    /// This move turned the press into a drag.
    Started,
    /// The drag goes on.
    Dragging,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Released {
    pub dragged: bool,
    /// The click count the press had.
    pub clicks: usize,
}

#[derive(Debug, Default)]
pub struct Gesture {
    press: Option<(Point<Pixels>, usize)>,
    dragging: bool,
}

impl Gesture {
    pub fn press(&mut self, at: Point<Pixels>, clicks: usize) {
        self.press = Some((at, clicks));
        self.dragging = false;
    }

    pub fn is_pressed(&self) -> bool {
        self.press.is_some()
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// The click count of the press in progress.
    pub fn clicks(&self) -> usize {
        self.press.map_or(0, |(_, clicks)| clicks)
    }

    /// Whether moving to `to` starts or continues a drag. A press with several
    /// clicks (double, triple) drags at once.
    pub fn moved(&mut self, to: Point<Pixels>) -> Moved {
        let Some((from, clicks)) = self.press else {
            return Moved::Ignored;
        };
        if self.dragging {
            return Moved::Dragging;
        }
        let (dx, dy) = (f32::from(to.x - from.x), f32::from(to.y - from.y));
        if clicks < 2 && dx.hypot(dy) < DRAG_THRESHOLD {
            return Moved::Ignored;
        }
        self.dragging = true;
        Moved::Started
    }

    pub fn release(&mut self) -> Option<Released> {
        let (_, clicks) = self.press.take()?;
        Some(Released {
            dragged: std::mem::take(&mut self.dragging),
            clicks,
        })
    }
}

/// How fast a drag at height `y` scrolls a viewport spanning `top..bottom`,
/// in pixels per second (negative scrolls up); zero away from the edges.
pub fn edge_scroll(y: Pixels, top: Pixels, bottom: Pixels) -> f32 {
    let (y, top, bottom) = (f32::from(y), f32::from(top), f32::from(bottom));
    let depth_top = top + EDGE_ZONE - y;
    let depth_bottom = y - (bottom - EDGE_ZONE);
    let speed = |depth: f32| {
        let t = (depth / (EDGE_ZONE * 2.)).clamp(0., 1.);
        EDGE_SLOW + (EDGE_FAST - EDGE_SLOW) * t * t
    };
    if depth_top > 0. {
        -speed(depth_top)
    } else if depth_bottom > 0. {
        speed(depth_bottom)
    } else {
        0.
    }
}

#[cfg(test)]
#[path = "tests/gesture.rs"]
mod tests;
