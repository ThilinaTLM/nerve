//! Fade of freshly revealed streaming text (`streaming-fade.ts`). Pure and
//! clock-free: callers pass timestamps. Offsets are byte offsets, so a
//! segment maps straight onto a `StyledText` highlight range.

use std::ops::Range;
use std::time::Duration;

use gpui::HighlightStyle;

use super::tokens::{EASE_OUT, STREAM_FADE};

/// Leading lines a windowed text may drop in one update and still track.
const MAX_DROPPED_LINES: usize = 16;
/// Hard cap on simultaneously fading chunks; older ones merge.
pub const MAX_FRESH_CHUNKS: usize = 32;

/// If `next` equals `previous` minus some whole leading lines (plus any
/// appended text), the number of dropped bytes.
fn dropped_head_len(previous: &str, next: &str) -> Option<usize> {
    let mut newline = None::<usize>;
    for _ in 0..MAX_DROPPED_LINES {
        let from = newline.map_or(0, |n| n + 1);
        let found = previous[from..].find('\n')? + from;
        newline = Some(found);
        let dropped = found + 1;
        if next.len() >= previous.len() - dropped && next.starts_with(&previous[dropped..]) {
            return Some(dropped);
        }
    }
    None
}

/// A fading range: its opacity is `alpha`.
#[derive(Clone, Debug, PartialEq)]
pub struct FadeSegment {
    pub range: Range<usize>,
    pub alpha: f32,
}

impl FadeSegment {
    /// The highlight that draws the range at `alpha`. It uses `fade_out`,
    /// which scales whatever colour the text already has (syntax, links): a
    /// translucent `color` would be blended over the base colour by
    /// `TextStyle::highlight` and not fade at all.
    pub fn highlight(&self) -> (Range<usize>, HighlightStyle) {
        (
            self.range.clone(),
            HighlightStyle {
                fade_out: Some(1. - self.alpha),
                ..Default::default()
            },
        )
    }
}

#[derive(Clone, Debug)]
struct Chunk {
    range: Range<usize>,
    at: Duration,
}

/// Tracks which ranges of a growing text were revealed recently enough to be
/// fading in. Each update that extends the text records one chunk, so a
/// per-frame reveal yields about fade / frame-time live chunks. A windowed
/// text (a code tail) may drop whole leading lines while it grows; chunks
/// shift with it. Any other rewrite clears all chunks: nothing fades on
/// rewrite.
#[derive(Clone, Debug)]
pub struct ChunkFade {
    fade: Duration,
    text: String,
    chunks: Vec<Chunk>,
    appended: Option<Range<usize>>,
}

impl Default for ChunkFade {
    fn default() -> Self {
        Self::new("")
    }
}

impl ChunkFade {
    /// `initial` is already visible and never fades.
    pub fn new(initial: &str) -> Self {
        Self {
            fade: STREAM_FADE,
            text: initial.to_owned(),
            chunks: Vec::new(),
            appended: None,
        }
    }

    pub fn fresh_count(&self) -> usize {
        self.chunks.len()
    }

    /// Range appended by the latest update, if it was an append.
    pub fn last_appended(&self) -> Option<Range<usize>> {
        self.appended.clone()
    }

    /// When the youngest chunk finishes fading, if any is live.
    pub fn settles_at(&self) -> Option<Duration> {
        self.chunks.last().map(|chunk| chunk.at + self.fade)
    }

    pub fn update(&mut self, text: &str, now: Duration) {
        if text == self.text {
            return;
        }
        self.appended = None;
        let mut base = self.text.len();
        if !text.starts_with(&self.text) {
            let Some(shift) = dropped_head_len(&self.text, text) else {
                self.text = text.to_owned();
                self.chunks.clear();
                return;
            };
            self.shift(shift);
            base = self.text.len() - shift;
        }
        self.text = text.to_owned();
        self.prune(now);
        if text.len() > base {
            self.appended = Some(base..text.len());
            self.chunks.push(Chunk {
                range: base..text.len(),
                at: now,
            });
        }
        while self.chunks.len() > MAX_FRESH_CHUNKS {
            // Merge the two oldest, keeping the older age: the younger part
            // settles slightly early rather than flashing back to transparent.
            let next = self.chunks.remove(1);
            let oldest = &mut self.chunks[0];
            oldest.range.end = next.range.end;
        }
    }

    fn shift(&mut self, offset: usize) {
        self.chunks = self
            .chunks
            .iter()
            .filter_map(|chunk| {
                let start = chunk.range.start.saturating_sub(offset);
                let end = chunk.range.end.checked_sub(offset)?;
                (end > start).then_some(Chunk {
                    range: start..end,
                    at: chunk.at,
                })
            })
            .collect();
    }

    /// Forget every chunk; the current text is treated as settled.
    pub fn settle(&mut self) {
        self.chunks.clear();
    }

    pub fn prune(&mut self, now: Duration) {
        let fade = self.fade;
        self.chunks
            .retain(|chunk| now.saturating_sub(chunk.at) < fade);
    }

    /// The fading ranges within `window`, oldest first, with their opacity
    /// at `now` (ease-out from 0 to 1 over the fade). Settled text has no
    /// entry. Draw them with `FadeSegment::highlight` (or `highlights`).
    pub fn segments(&self, window: Range<usize>, now: Duration) -> Vec<FadeSegment> {
        self.chunks
            .iter()
            .filter_map(|chunk| {
                let age = now.saturating_sub(chunk.at);
                if age >= self.fade {
                    return None;
                }
                let start = chunk.range.start.max(window.start);
                let end = chunk.range.end.min(window.end);
                (end > start).then(|| FadeSegment {
                    range: start..end,
                    alpha: EASE_OUT.ease(age.as_secs_f32() / self.fade.as_secs_f32()),
                })
            })
            .collect()
    }

    /// `segments` as `StyledText` highlights.
    pub fn highlights(
        &self,
        window: Range<usize>,
        now: Duration,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        self.segments(window, now)
            .iter()
            .map(FadeSegment::highlight)
            .collect()
    }
}

#[cfg(test)]
#[path = "tests/fade.rs"]
mod tests;
