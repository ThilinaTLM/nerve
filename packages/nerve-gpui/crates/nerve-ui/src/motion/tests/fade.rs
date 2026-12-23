use super::*;

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn fresh(fade: &ChunkFade, window: Range<usize>, now: u64) -> Vec<Range<usize>> {
    fade.segments(window, ms(now))
        .into_iter()
        .map(|s| s.range)
        .collect()
}

#[test]
fn never_fades_text_visible_at_creation() {
    let fade = ChunkFade::new("hello");
    assert!(fade.segments(0..5, ms(0)).is_empty());
}

#[test]
fn records_one_chunk_per_append_with_eased_alpha() {
    let mut fade = ChunkFade::default();
    fade.update("ab", ms(0));
    fade.update("abcd", ms(16));
    assert_eq!(fade.fresh_count(), 2);
    let segments = fade.segments(0..4, ms(50));
    assert_eq!(
        segments.iter().map(|s| s.range.clone()).collect::<Vec<_>>(),
        [0..2, 2..4]
    );
    // Older chunks are more opaque; both are strictly between 0 and 1.
    assert!(segments[0].alpha > segments[1].alpha);
    assert!(segments[1].alpha > 0. && segments[0].alpha < 1.);
}

#[test]
fn settles_chunks_once_they_are_older_than_the_fade() {
    let mut fade = ChunkFade::default();
    fade.update("ab", ms(0));
    fade.update("abcd", ms(150));
    assert_eq!(fresh(&fade, 0..4, 230), vec![2..4]);
    fade.prune(ms(230));
    assert_eq!(fade.fresh_count(), 1);
    assert_eq!(fade.settles_at(), Some(ms(150) + STREAM_FADE));
}

#[test]
fn clears_every_chunk_when_the_text_is_rewritten() {
    let mut fade = ChunkFade::default();
    fade.update("abc", ms(0));
    fade.update("xbcd", ms(10));
    assert_eq!(fade.fresh_count(), 0);
    fade.update("xb", ms(20));
    assert_eq!(fade.fresh_count(), 0);
}

#[test]
fn follows_a_tail_window_that_drops_leading_lines_while_growing() {
    let mut fade = ChunkFade::new("a\nb");
    fade.update("a\nbc", ms(0));
    // The window keeps the last two lines: "a\n" drops, "\nd" arrives.
    fade.update("bc\nd", ms(10));
    assert_eq!(fresh(&fade, 0..4, 20), [1..2, 2..4]);
    assert_eq!(fade.last_appended(), Some(2..4));
    fade.update("zz", ms(30));
    assert_eq!(fade.last_appended(), None);
}

#[test]
fn caps_live_chunks_by_merging_the_oldest() {
    let mut fade = ChunkFade::default();
    let mut text = String::new();
    for index in 0..MAX_FRESH_CHUNKS as u64 + 5 {
        text.push('x');
        fade.update(&text, ms(index));
    }
    assert_eq!(fade.fresh_count(), MAX_FRESH_CHUNKS);
    let segments = fade.segments(0..text.len(), ms(100));
    assert_eq!(segments[0].range.start, 0);
    assert_eq!(segments.last().unwrap().range.end, text.len());
}

#[test]
fn clips_segments_to_a_moving_window() {
    let mut fade = ChunkFade::new("0123");
    fade.update("01234567", ms(0));
    assert_eq!(fresh(&fade, 2..6, 10), vec![4..6]);
    assert!(fade.segments(5..5, ms(10)).is_empty());
}

#[test]
fn offsets_are_byte_offsets_on_char_boundaries() {
    let mut fade = ChunkFade::new("é");
    fade.update("é😀", ms(0));
    assert_eq!(fade.last_appended(), Some(2..6));
}

#[test]
fn highlights_fade_the_text_colour() {
    let mut fade = ChunkFade::new("");
    fade.update("hello", ms(0));
    let (range, style) = fade.highlights(0..5, ms(55)).remove(0);
    assert_eq!(range, 0..5);
    let base = gpui::TextStyle {
        color: gpui::hsla(0., 0., 0.9, 1.),
        ..Default::default()
    };
    let faded = base.highlight(style).color.a;
    let alpha = fade.segments(0..5, ms(55))[0].alpha;
    assert!((faded - alpha).abs() < 1e-5, "{faded} vs {alpha}");
    assert!(faded > 0. && faded < 1.);
}
