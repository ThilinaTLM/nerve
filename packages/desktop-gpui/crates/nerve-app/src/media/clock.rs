//! Which video frame to show at a given media time, and the wall clock used
//! when there is no audio to follow.

use std::time::Instant;

/// Index of the frame to show at `now` seconds: the latest one whose
/// presentation time has passed. Earlier frames are late and get dropped.
/// `None` when the first frame is not due yet.
pub fn due_frame(pts: impl IntoIterator<Item = f64>, now: f64) -> Option<usize> {
    let mut due = None;
    for (ix, pts) in pts.into_iter().enumerate() {
        if pts <= now {
            due = Some(ix);
        } else {
            break;
        }
    }
    due
}

/// A media clock that follows the system clock, for video without audio and
/// as the fallback when the audio path ends early.
#[derive(Debug, Clone)]
pub struct WallClock {
    base: f64,
    started: Option<Instant>,
    speed: f64,
}

impl WallClock {
    pub fn new(position: f64) -> Self {
        Self {
            base: position,
            started: None,
            speed: 1.,
        }
    }

    pub fn position(&self) -> f64 {
        match self.started {
            Some(t) => self.base + t.elapsed().as_secs_f64() * self.speed,
            None => self.base,
        }
    }

    pub fn play(&mut self) {
        if self.started.is_none() {
            self.started = Some(Instant::now());
        }
    }

    pub fn pause(&mut self) {
        self.base = self.position();
        self.started = None;
    }

    pub fn seek(&mut self, position: f64) {
        self.base = position;
        if self.started.is_some() {
            self.started = Some(Instant::now());
        }
    }

    pub fn set_speed(&mut self, speed: f64) {
        self.base = self.position();
        if self.started.is_some() {
            self.started = Some(Instant::now());
        }
        self.speed = speed;
    }
}

/// `m:ss` or `h:mm:ss`, sized to the total so both sides line up.
pub fn format_time(seconds: f64, total: f64) -> String {
    let s = if seconds.is_finite() {
        seconds.max(0.)
    } else {
        0.
    } as u64;
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if total >= 3600. {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{}:{s:02}", h * 60 + m)
    }
}

#[cfg(test)]
#[path = "tests/clock.rs"]
mod tests;
