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
