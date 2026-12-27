//! Scroll control of the transcript, on top of gpui's own tail following.
//! The list already
//! follows the tail while at the end and stops when the wheel goes up; this
//! adds what it lacks: scroll keys, a 32 px resume zone, "Jump to latest",
//! edge fades and the remembered position of closed conversations. Rules are
//! pure functions and small state machines, unit-tested in `tests/scroll.rs`.

use std::collections::HashMap;
use std::time::Duration;
use web_time::Instant;

use gpui::{Global, ListOffset, ListState, Pixels, point, px};
use nerve_ui::motion::{ENTER, Glide};

/// Within this distance of the end the reader counts as at the end and
/// following resumes (`BOTTOM_THRESHOLD_PX` in the web).
pub const RESUME_WITHIN: f32 = 32.;
/// "Jump to latest" shows once the reader has been away this long, so rows
/// that are still being measured never make it flash (`SHOW_LATEST_DELAY_MS`).
const SHOW_LATEST_DELAY: Duration = Duration::from_millis(120);
/// Beyond this distance a smooth scroll would have to measure every row on
/// the way (`SMOOTH_JUMP_MAX_PX`).
const SMOOTH_JUMP_MAX: f32 = 2400.;
/// How long the animated part of "Jump to latest" takes.
const JUMP_DURATION: Duration = Duration::from_millis(280);
/// Height of the gradients at the top and bottom edge.
pub const EDGE_FADE_HEIGHT: Pixels = px(24.);
const EDGE_FADE_DURATION: Duration = Duration::from_millis(150);
/// An edge fade appears once content lies this far beyond the edge.
const EDGE_EPSILON: f32 = 1.;
/// Arrow keys scroll by this much; pages by `PAGE_FRACTION` of the viewport.
const LINE: f32 = 40.;
const PAGE_FRACTION: f32 = 0.9;
/// A key's scroll ends once less than this is left.
const GLIDE_EPSILON: f32 = 0.5;

// ---- Pure rules --------------------------------------------------------

/// How far below the top a revealed row starts.
pub const REVEAL_MARGIN: Pixels = px(40.);

/// Whether the reader is at the end: following, or within the resume zone.
pub fn at_end(following: bool, distance_from_end: f32) -> bool {
    following || distance_from_end <= RESUME_WITHIN
}

/// Whether a scroll that left the reader `distance` from the end, after
/// `before`, resumes following: only one towards the end. A finger or a
/// trackpad moves away in steps shorter than the resume zone.
pub fn resumes(distance: f32, before: f32) -> bool {
    distance <= RESUME_WITHIN && distance < before
}

/// A key that scrolls the transcript when it has focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollKey {
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
}

impl ScrollKey {
    /// gpui key names; Space pages down, Shift+Space up.
    pub fn parse(key: &str, shift: bool) -> Option<Self> {
        Some(match key {
            "up" => Self::Up,
            "down" => Self::Down,
            "pageup" => Self::PageUp,
            "pagedown" => Self::PageDown,
            "home" => Self::Home,
            "end" => Self::End,
            "space" if shift => Self::PageUp,
            "space" => Self::PageDown,
            _ => return None,
        })
    }

    /// Keys that move away from the end stop following.
    pub fn away_from_end(self) -> bool {
        matches!(self, Self::Up | Self::PageUp | Self::Home)
    }
}

/// How "Jump to latest" gets to the end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JumpPlan {
    /// Pixels to jump at once first (none for a near target).
    pub skip: f32,
    /// Pixels left to animate.
    pub animate: f32,
}

pub fn plan_jump(distance_from_end: f32, viewport: f32) -> JumpPlan {
    let distance = distance_from_end.max(0.);
    if distance <= SMOOTH_JUMP_MAX {
        JumpPlan {
            skip: 0.,
            animate: distance,
        }
    } else {
        let animate = viewport.clamp(0., distance);
        JumpPlan {
            skip: distance - animate,
            animate,
        }
    }
}

/// The scroll top during a jump: `remaining` px short of the end at the
/// start, closing in with eased `progress` (0..=1). The end is read live, so
/// growth during the animation is followed.
pub fn jump_scroll_top(end: f32, remaining: f32, eased: f32) -> f32 {
    end - remaining * (1. - eased)
}

/// Moves `current` toward `target` at a full 0..=1 sweep per `duration`.
pub fn step_toward(current: f32, target: f32, dt: Duration, duration: Duration) -> f32 {
    let step = dt.as_secs_f32() / duration.as_secs_f32();
    if target > current {
        (current + step).min(target)
    } else {
        (current - step).max(target)
    }
}

/// Decides when "Jump to latest" is offered: only after the reader has been
/// away from the end for `SHOW_LATEST_DELAY`.
#[derive(Debug, Default)]
pub struct LatestTracker {
    away_since: Option<Instant>,
}

/// `shown`, and how long until it changes if that is pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LatestState {
    pub shown: bool,
    pub wake_in: Option<Duration>,
}

impl LatestTracker {
    pub fn update(&mut self, now: Instant, away: bool) -> LatestState {
        if !away {
            self.away_since = None;
            return LatestState {
                shown: false,
                wake_in: None,
            };
        }
        let since = *self.away_since.get_or_insert(now);
        let waited = now.saturating_duration_since(since);
        match SHOW_LATEST_DELAY
            .checked_sub(waited)
            .filter(|d| !d.is_zero())
        {
            Some(left) => LatestState {
                shown: false,
                wake_in: Some(left),
            },
            None => LatestState {
                shown: true,
                wake_in: None,
            },
        }
    }
}

/// Opacity of the top and bottom edge gradients.
#[derive(Debug, Default)]
pub struct EdgeFades {
    top: f32,
    bottom: f32,
    last: Option<Instant>,
}

impl EdgeFades {
    /// Returns `(top, bottom, animating)`. Reduced motion jumps.
    pub fn update(
        &mut self,
        now: Instant,
        more_above: bool,
        more_below: bool,
        reduce_motion: bool,
    ) -> (f32, f32, bool) {
        let (top_target, bottom_target) = (more_above as u8 as f32, more_below as u8 as f32);
        if reduce_motion {
            (self.top, self.bottom) = (top_target, bottom_target);
        } else {
            let dt = self
                .last
                .map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
            self.top = step_toward(self.top, top_target, dt, EDGE_FADE_DURATION);
            self.bottom = step_toward(self.bottom, bottom_target, dt, EDGE_FADE_DURATION);
        }
        let animating = self.top != top_target || self.bottom != bottom_target;
        self.last = animating.then_some(now);
        (self.top, self.bottom, animating)
    }
}

// ---- Remembered positions ---------------------------------------------

/// Where a conversation was left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Remembered {
    pub offset: ListOffset,
    pub at_end: bool,
}

/// Positions of closed conversations, in memory only (as in the web).
#[derive(Default)]
pub struct RememberedScroll(HashMap<String, Remembered>);

impl Global for RememberedScroll {}

impl RememberedScroll {
    pub fn put(&mut self, conversation_id: &str, position: Remembered) {
        self.0.insert(conversation_id.to_string(), position);
    }

    pub fn take(&mut self, conversation_id: &str) -> Option<Remembered> {
        self.0.remove(conversation_id)
    }
}

// ---- Controller --------------------------------------------------------

struct Jump {
    started: Instant,
    remaining: f32,
}

/// What a render needs from the controller.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub show_latest: bool,
    pub top_fade: f32,
    pub bottom_fade: f32,
    /// Another frame is needed (a jump, key scroll or fade is running).
    pub animating: bool,
    /// Re-render after this long (the "Jump to latest" delay).
    pub wake_in: Option<Duration>,
}

pub struct ScrollController {
    list: ListState,
    latest: LatestTracker,
    fades: EdgeFades,
    jump: Option<Jump>,
    /// What scroll keys still have to scroll.
    glide: Glide,
    /// A row put at the very top that still has to come clear of the fade,
    /// and whether the rows around it are laid out.
    revealing: Option<(usize, bool)>,
    /// The distance from the end at the last frame or scroll.
    distance: f32,
}

impl ScrollController {
    pub fn new(list: ListState) -> Self {
        Self {
            list,
            latest: LatestTracker::default(),
            fades: EdgeFades::default(),
            jump: None,
            glide: Glide::default(),
            revealing: None,
            distance: 0.,
        }
    }

    /// Distance from the end in pixels, from the last layout.
    pub fn distance_from_end(&self) -> f32 {
        let max = f32::from(self.list.max_offset_for_scrollbar().y);
        let top = -f32::from(self.list.scroll_px_offset_for_scrollbar().y);
        (max - top).max(0.)
    }

    fn scroll_top(&self) -> f32 {
        -f32::from(self.list.scroll_px_offset_for_scrollbar().y)
    }

    fn viewport(&self) -> f32 {
        f32::from(self.list.viewport_bounds().size.height)
    }

    pub fn at_end(&self) -> bool {
        at_end(self.list.is_following_tail(), self.distance_from_end())
    }

    fn set_scroll_top(&self, top: f32) {
        self.list
            .set_offset_from_scrollbar(point(px(0.), px(-top.max(0.))));
    }

    /// The reader scrolled (read after the list's handler returned): a jump
    /// in progress yields to them, and reaching the resume zone resumes
    /// following.
    pub fn scrolled(&mut self) {
        self.halt();
        self.revealing = None;
        self.resume_if_near_end();
    }

    /// Ends the scrolls in progress where they are.
    fn halt(&mut self) {
        self.jump = None;
        self.glide = Glide::default();
    }

    fn resume_if_near_end(&mut self) {
        let distance = self.distance_from_end();
        if !self.list.is_following_tail() && resumes(distance, self.distance) {
            self.list.set_follow_mode(gpui::FollowMode::Tail);
        }
        self.note_distance();
    }

    fn note_distance(&mut self) {
        self.distance = if self.list.is_following_tail() {
            0.
        } else {
            self.distance_from_end()
        };
    }

    /// A scroll key aimed at the transcript.
    pub fn key(&mut self, key: ScrollKey, reduce_motion: bool) {
        self.jump = None;
        if key.away_from_end() {
            self.list.pause_following_tail();
        }
        let page = self.viewport() * PAGE_FRACTION;
        let distance = match key {
            ScrollKey::Up => -LINE,
            ScrollKey::Down => LINE,
            ScrollKey::PageUp => -page,
            ScrollKey::PageDown => page,
            ScrollKey::Home => {
                self.halt();
                self.list.scroll_to(ListOffset {
                    item_ix: 0,
                    offset_in_item: px(0.),
                });
                0.
            }
            ScrollKey::End => {
                self.halt();
                self.list.set_follow_mode(gpui::FollowMode::Tail);
                0.
            }
        };
        if !reduce_motion {
            // The next frame starts on it.
            self.glide.push(distance);
            return;
        }
        self.list.scroll_by(px(distance));
        self.resume_if_near_end();
    }

    /// Puts the row near the top, clear of the fade, for the message
    /// shortcuts.
    pub fn reveal(&mut self, ix: usize) {
        self.halt();
        self.list.pause_following_tail();
        self.list.scroll_to(ListOffset {
            item_ix: ix,
            offset_in_item: px(0.),
        });
        self.list.scroll_by(-REVEAL_MARGIN);
        self.resume_if_near_end();
    }

    /// [`Self::reveal`] for a row anywhere in the list. Rows never drawn have
    /// no height yet, so the row goes to the top first, which the list can do
    /// without heights, and gets its margin once its neighbours are laid out.
    pub fn reveal_far(&mut self, ix: usize) {
        self.halt();
        self.list.pause_following_tail();
        self.list.scroll_to(ListOffset {
            item_ix: ix,
            offset_in_item: px(0.),
        });
        self.revealing = Some((ix, false));
    }

    /// "Jump to latest".
    pub fn jump_to_latest(&mut self, reduce_motion: bool, now: Instant) {
        self.glide = Glide::default();
        let plan = plan_jump(self.distance_from_end(), self.viewport());
        if reduce_motion || plan.animate <= 0. {
            self.jump = None;
            self.list.set_follow_mode(gpui::FollowMode::Tail);
            return;
        }
        if plan.skip > 0. {
            self.set_scroll_top(self.scroll_top() + plan.skip);
        }
        self.jump = Some(Jump {
            started: now,
            remaining: plan.animate,
        });
    }

    /// Advances the jump and fades, and says what to draw. Called from render,
    /// before the list lays out.
    pub fn frame(&mut self, now: Instant, reduce_motion: bool) -> Frame {
        let mut animating = false;
        match self.revealing.take() {
            Some((ix, false)) => {
                self.revealing = Some((ix, true));
                animating = true;
            }
            Some((ix, true)) => self.reveal(ix),
            None => {}
        }
        if let Some(jump) = &self.jump {
            let progress = now.saturating_duration_since(jump.started).as_secs_f32()
                / JUMP_DURATION.as_secs_f32();
            if progress >= 1. {
                self.jump = None;
                self.list.set_follow_mode(gpui::FollowMode::Tail);
            } else {
                let end = f32::from(self.list.max_offset_for_scrollbar().y);
                self.set_scroll_top(jump_scroll_top(end, jump.remaining, ENTER.ease(progress)));
                animating = true;
            }
        }
        if self.glide.active() {
            self.list.scroll_by(px(self.glide.step(now, GLIDE_EPSILON)));
            self.resume_if_near_end();
            if self.list.is_following_tail() {
                self.glide = Glide::default();
            }
            animating |= self.glide.active();
        }
        // Rows that arrive while the reader is away move the end.
        self.note_distance();
        let jumping = self.jump.is_some();
        let away = !self.at_end() || jumping;
        let latest = self.latest.update(now, away);
        let more_above = self.scroll_top() > EDGE_EPSILON;
        let more_below = self.distance_from_end() > EDGE_EPSILON;
        let (top_fade, bottom_fade, fading) =
            self.fades
                .update(now, more_above, more_below, reduce_motion);
        Frame {
            show_latest: latest.shown && !jumping,
            top_fade,
            bottom_fade,
            animating: animating || fading,
            wake_in: latest.wake_in,
        }
    }

    pub fn remember(&self) -> Remembered {
        Remembered {
            offset: self.list.logical_scroll_top(),
            at_end: self.at_end(),
        }
    }

    /// Puts a freshly filled list back where the reader left it.
    pub fn restore(&mut self, position: Remembered) {
        if position.at_end {
            return;
        }
        self.list.scroll_to(position.offset);
    }
}

#[cfg(test)]
#[path = "tests/scroll.rs"]
mod tests;
