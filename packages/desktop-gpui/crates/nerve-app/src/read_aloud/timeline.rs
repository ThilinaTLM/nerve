//! Which sentence is audible: every sentence starts at the number of samples
//! before it, compared with the output's clock.

use std::ops::Range;

/// A sentence in the audio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spoken {
    /// The request it belongs to.
    pub piece: usize,
    /// Bytes of the request's text; `None` when the daemon did not say.
    pub range: Option<Range<usize>>,
}

#[derive(Default)]
pub struct Timeline {
    /// (start in seconds, sentence), ascending.
    entries: Vec<(f64, Spoken)>,
    end: f64,
}

impl Timeline {
    /// Adds a sentence right after the last one.
    pub fn push(&mut self, seconds: f64, spoken: Spoken) {
        self.entries.push((self.end, spoken));
        self.end += seconds;
    }

    /// The sentence audible at `position` seconds.
    pub fn at(&self, position: f64) -> Option<&Spoken> {
        let after = self
            .entries
            .partition_point(|(start, _)| *start <= position);
        Some(&self.entries.get(after.checked_sub(1)?)?.1)
    }

    /// Whether `piece` has started at `position`; also when it made no audio,
    /// so waiting for it ends.
    pub fn started(&self, piece: usize, position: f64) -> bool {
        self.entries
            .iter()
            .find(|(_, spoken)| spoken.piece == piece)
            .is_none_or(|(start, _)| *start <= position)
    }
}

#[cfg(test)]
#[path = "tests/timeline.rs"]
mod tests;
