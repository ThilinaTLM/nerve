//! Streaming reveal pacer (`streaming-reveal.ts`). Pure and clock-free: the
//! caller supplies frame deltas. Lengths count `char`s, so revealing never
//! splits a UTF-8 sequence (see `reveal_prefix`).

/// Slowest reveal speed, so a trickling stream still reads as typing.
pub const MIN_CPS: f32 = 45.;
/// Revealed text trails the received text by roughly this long (seconds).
pub const TARGET_LAG_S: f32 = 0.25;
/// Once the source is complete, drain the remaining backlog within this.
pub const DONE_FLUSH_S: f32 = 0.15;
/// Never hold back more than this many characters; older text snaps in.
pub const MAX_BACKLOG_CHARS: usize = 1200;
/// Time constant of the reveal speed's exponential smoothing.
pub const SMOOTH_TAU_MS: f32 = 180.;

/// Paces how much of a growing streaming text is revealed. The wanted rate
/// adapts to the backlog (exponential catch-up with a floor) and the applied
/// rate eases toward it, so bursty deltas become an even per-frame reveal
/// without a speed sawtooth and without drifting behind the source.
#[derive(Clone, Debug)]
pub struct RevealPacer {
    shown: usize,
    target: usize,
    carry: f32,
    done: bool,
    done_rate: f32,
    rate: f32,
    target_lag_s: f32,
}

impl RevealPacer {
    /// Starts fully revealed, so remounts never replay visible text.
    pub fn new(initial_len: usize) -> Self {
        Self {
            shown: initial_len,
            target: initial_len,
            carry: 0.,
            done: false,
            done_rate: 0.,
            rate: MIN_CPS,
            target_lag_s: TARGET_LAG_S,
        }
    }

    pub fn with_target_lag(mut self, seconds: f32) -> Self {
        self.target_lag_s = seconds;
        self
    }

    /// Characters per second applied on the most recent frame.
    pub fn current_rate(&self) -> f32 {
        self.rate
    }

    pub fn shown_len(&self) -> usize {
        self.shown
    }

    pub fn target_len(&self) -> usize {
        self.target
    }

    pub fn settled(&self) -> bool {
        self.shown >= self.target
    }

    pub fn set_target(&mut self, len: usize, done: bool) {
        self.target = len;
        // Drain linearly from the moment the source completes, so the flush
        // finishes on time instead of approaching the end asymptotically.
        if done && !self.done {
            self.done_rate = self.target.saturating_sub(self.shown) as f32 / DONE_FLUSH_S;
        }
        self.done = done;
        if self.shown > self.target {
            self.shown = self.target;
            self.carry = 0.;
        }
    }

    /// Reveal everything immediately (reduced motion, unpaced consumers).
    pub fn snap(&mut self) {
        self.shown = self.target;
        self.carry = 0.;
        self.rate = MIN_CPS;
    }

    /// Advance by one frame and return the revealed length.
    pub fn advance(&mut self, dt_ms: f32) -> usize {
        let dt = dt_ms.max(0.);
        let k = 1. - (-dt / SMOOTH_TAU_MS).exp();
        if self.settled() {
            self.rate += (MIN_CPS - self.rate) * k;
            return self.shown;
        }
        if self.target - self.shown > MAX_BACKLOG_CHARS {
            self.shown = self.target - MAX_BACKLOG_CHARS;
        }
        let backlog = (self.target - self.shown) as f32;
        let wanted = MIN_CPS.max(backlog / self.target_lag_s);
        self.rate = MIN_CPS.max(self.rate + (wanted - self.rate) * k);
        let mut rate = self.rate;
        if self.done {
            rate = rate.max(self.done_rate);
        }
        self.carry += rate * dt / 1000.;
        let step = self.carry.floor();
        self.carry -= step;
        self.shown = (self.shown + step as usize).min(self.target);
        if self.settled() {
            self.carry = 0.;
        }
        self.shown
    }
}

/// The byte offset after the first `chars` characters of `text`.
pub fn char_to_byte(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(index, _)| index)
}

/// The first `chars` characters of `text`.
pub fn reveal_prefix(text: &str, chars: usize) -> &str {
    &text[..char_to_byte(text, chars)]
}

/// Clamp a byte length up to the next char boundary, the Rust form of the
/// web's `revealBoundary` (which never splits a surrogate pair).
pub fn reveal_boundary(text: &str, len: usize) -> usize {
    let mut len = len.min(text.len());
    while !text.is_char_boundary(len) {
        len += 1;
    }
    len
}

#[cfg(test)]
#[path = "tests/reveal.rs"]
mod tests;
