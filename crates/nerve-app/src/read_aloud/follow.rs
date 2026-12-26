//! Keeping the sentence being read in view (the web's `read-aloud-follow.ts`):
//! where to scroll, the smooth scroll, and where a reading of the visible page
//! starts.

use std::ops::Range;
use std::time::Duration;
use web_time::Instant;

use nerve_ui::motion::ENTER;

/// The part of the viewport (fractions of its height) the read point is kept
/// in.
const BAND: (f32, f32) = (0.2, 0.7);
const GLIDE_DURATION: Duration = Duration::from_millis(280);
/// A longer way is jumped, except for its last viewport.
const GLIDE_MAX: f32 = 2400.;
/// Below this scroll offset a pane counts as scrolled to the top.
const AT_TOP: f32 = 4.;

/// How far to scroll down (negative: up) to bring `point`, in pixels from the
/// top of the viewport, back into the band; `None` while it is inside. A point
/// outside lands at the band's top, so the pane moves in a few larger steps
/// rather than at every sentence. One taller than the band counts as inside
/// while its top is.
pub fn follow_distance(viewport: f32, point: Range<f32>) -> Option<f32> {
    if viewport <= 0. {
        return None;
    }
    let (top, bottom) = (viewport * BAND.0, viewport * BAND.1);
    let tall = point.end - point.start > bottom - top;
    let inside = point.start >= top && point.start <= bottom && (point.end <= bottom || tall);
    (!inside).then_some(point.start - top)
}

/// A smooth scroll in progress.
pub struct Glide {
    started: Instant,
    distance: f32,
    done: f32,
}

impl Glide {
    /// Plans a scroll by `distance`: how much to scroll at once, and the glide
    /// for the rest.
    pub fn plan(
        distance: f32,
        viewport: f32,
        reduce_motion: bool,
        now: Instant,
    ) -> (f32, Option<Self>) {
        if reduce_motion {
            return (distance, None);
        }
        let glide = if distance.abs() <= GLIDE_MAX {
            distance
        } else {
            viewport.min(GLIDE_MAX).copysign(distance)
        };
        let glide = Self {
            started: now,
            distance: glide,
            done: 0.,
        };
        (distance - glide.distance, Some(glide))
    }

    /// What to scroll in this frame, and whether the glide goes on.
    pub fn step(&mut self, now: Instant) -> (f32, bool) {
        let progress = now.saturating_duration_since(self.started).as_secs_f32()
            / GLIDE_DURATION.as_secs_f32();
        let target = if progress >= 1. {
            self.distance
        } else {
            self.distance * ENTER.ease(progress)
        };
        let step = target - self.done;
        self.done = target;
        (step, progress < 1.)
    }
}

/// Whether a view follows the reading it shows, and the scroll in progress.
#[derive(Default)]
pub struct Follower {
    pub following: bool,
    glide: Option<Glide>,
    /// The read point the view last followed to.
    seen: Option<Range<usize>>,
}

impl Follower {
    /// Follows a reading that starts now, or again.
    pub fn follow(&mut self) {
        *self = Self {
            following: true,
            ..Self::default()
        };
    }

    /// The user scrolled: the view stays where they put it.
    pub fn scrolled_away(&mut self) {
        self.following = false;
        self.glide = None;
    }

    /// Whether `point` is new, so the view has to look where it is.
    pub fn moved_to(&mut self, point: &Range<usize>) -> bool {
        if self.seen.as_ref() == Some(point) {
            return false;
        }
        self.seen = Some(point.clone());
        true
    }

    /// What to scroll in this frame, and whether another frame is needed.
    pub fn step(&mut self, now: Instant) -> Option<(f32, bool)> {
        let step = self.glide.as_mut()?.step(now);
        if !step.1 {
            self.glide = None;
        }
        Some(step)
    }

    /// Starts scrolling by `distance`; returns what to scroll at once.
    pub fn scroll(&mut self, distance: f32, viewport: f32, reduce_motion: bool) -> f32 {
        let (at_once, glide) = Glide::plan(distance, viewport, reduce_motion, Instant::now());
        self.glide = glide;
        at_once
    }
}

/// The block a reading of the visible page starts at: the first at the top of
/// the document, else the first whose top is in the viewport, else the one
/// that spans it. `blocks` are in pixels from the top of the viewport.
pub fn viewport_start_block(scroll_top: f32, viewport: f32, blocks: &[Range<f32>]) -> usize {
    if scroll_top <= AT_TOP {
        return 0;
    }
    blocks
        .iter()
        .position(|b| b.start >= 0. && b.start < viewport)
        .or_else(|| blocks.iter().position(|b| b.end > 0.))
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "tests/follow.rs"]
mod tests;
