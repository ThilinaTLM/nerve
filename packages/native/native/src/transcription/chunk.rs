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
mod tests {
    use super::*;

    #[test]
    fn a_clip_of_thirty_seconds_or_less_is_one_chunk() {
        let audio = vec![0.1; MAX_CHUNK];
        assert_eq!(split(&audio).len(), 1);
        assert!(split(&[]).is_empty());
    }

    #[test]
    fn the_cut_lands_in_the_quietest_frame_of_the_window() {
        let mut audio = vec![0.5; 45 * SAMPLE_RATE];
        let quiet = 24 * SAMPLE_RATE + 3 * FRAME;
        audio[quiet..quiet + FRAME].fill(0.0);
        // Quieter frames outside the window are ignored.
        audio[5 * SAMPLE_RATE..5 * SAMPLE_RATE + FRAME].fill(0.0);
        audio[35 * SAMPLE_RATE..35 * SAMPLE_RATE + FRAME].fill(0.0);
        assert_eq!(next_cut(&audio), quiet + FRAME / 2);
    }

    #[test]
    fn a_flat_window_cuts_at_its_start() {
        let audio = vec![0.5; 40 * SAMPLE_RATE];
        assert_eq!(next_cut(&audio), MIN_CUT + FRAME / 2);
    }

    #[test]
    fn chunks_cover_the_clip_and_stay_within_the_limit() {
        let audio: Vec<f32> = (0..8 * 60 * SAMPLE_RATE + 123)
            .map(|i| ((i % 97) as f32) / 97.0)
            .collect();
        let chunks = split(&audio);
        assert_eq!(chunks.iter().map(|c| c.len()).sum::<usize>(), audio.len());
        assert!(chunks.iter().all(|c| c.len() <= MAX_CHUNK));
        assert!(chunks[..chunks.len() - 1].iter().all(|c| c.len() > MIN_CUT));
    }
}
