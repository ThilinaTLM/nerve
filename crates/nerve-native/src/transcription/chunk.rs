//! Cuts long clips into chunks the encoder can take, at the quietest point of a window.

pub(crate) const SAMPLE_RATE: usize = 16_000;
/// A clip up to this long is one chunk.
pub(crate) const MAX_CHUNK_SECONDS: usize = 30;
/// Earliest cut into the remaining audio.
pub(crate) const MIN_CUT_SECONDS: usize = 20;
/// Length of one candidate frame; the cut lands in the middle of the quietest one.
pub(crate) const FRAME_MS: usize = 100;

const MAX_CHUNK: usize = MAX_CHUNK_SECONDS * SAMPLE_RATE;
const MIN_CUT: usize = MIN_CUT_SECONDS * SAMPLE_RATE;
const FRAME: usize = FRAME_MS * SAMPLE_RATE / 1000;

/// Sample index (into `audio`) where the next chunk ends. `audio.len()` when it fits in one chunk.
pub(crate) fn next_cut(audio: &[f32]) -> usize {
    if audio.len() <= MAX_CHUNK {
        return audio.len();
    }
    let mut best = (f32::INFINITY, MIN_CUT);
    let mut start = MIN_CUT;
    while start + FRAME <= MAX_CHUNK {
        let energy = audio[start..start + FRAME]
            .iter()
            .map(|s| s * s)
            .sum::<f32>();
        // Strictly lower only: ties keep the earlier frame.
        if energy < best.0 {
            best = (energy, start);
        }
        start += FRAME;
    }
    best.1 + FRAME / 2
}

/// Splits `audio` into consecutive chunks.
pub(crate) fn split(audio: &[f32]) -> Vec<&[f32]> {
    let mut chunks = Vec::new();
    let mut rest = audio;
    while !rest.is_empty() {
        let cut = next_cut(rest);
        chunks.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    chunks
}

#[cfg(test)]
#[path = "tests/chunk.rs"]
mod tests;
