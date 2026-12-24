use std::time::Duration;
use web_time::Instant;

use super::*;

#[test]
fn quotes_markdown_without_surrounding_blank_lines() {
    assert_eq!(
        quote_markdown("\n\nFirst line\n\n  second  \n\n"),
        "> First line\n>\n>   second"
    );
}

fn step(stream: &mut Stream, text: &str, streaming: bool, at: Instant) -> (usize, bool, bool) {
    let frame = stream.frame(text, streaming, streaming, at, false);
    (frame.decor.fades.len(), frame.animating, frame.finished)
}

#[test]
fn a_stream_never_replays_text_it_started_with() {
    let start = Instant::now();
    let mut stream = Stream::new("Already here.", start);
    let (fades, animating, _) = step(&mut stream, "Already here.", true, start);
    assert_eq!(fades, 0);
    assert!(!animating);
}

#[test]
fn appended_text_is_paced_and_fades_in() {
    let start = Instant::now();
    let mut stream = Stream::new("", start);
    let text = "a".repeat(200);
    step(&mut stream, &text, true, start);
    let at = start + Duration::from_millis(16);
    let frame = stream.frame(&text, true, true, at, false);
    let shown = frame.doc.blocks().map(|b| b.range.end).max().unwrap_or(0);
    assert!(
        shown > 0 && shown < 200,
        "revealed {shown} of 200 in one frame"
    );
    assert!(frame.animating);
    assert!(!frame.decor.fades.is_empty());
}

#[test]
fn a_finished_stream_drains_then_reports_finished() {
    let start = Instant::now();
    let mut stream = Stream::new("", start);
    let text = "word ".repeat(40);
    let mut at = start;
    let mut finished = false;
    for _ in 0..120 {
        at += Duration::from_millis(16);
        let (_, _, done) = step(&mut stream, &text, false, at);
        if done {
            finished = true;
            break;
        }
    }
    assert!(finished, "the reveal and fade settle within two seconds");
}

#[test]
fn reduced_motion_reveals_at_once() {
    let start = Instant::now();
    let mut stream = Stream::new("", start);
    let frame = stream.frame("All of it.", true, true, start, true);
    assert!(frame.decor.fades.is_empty());
    assert!(!frame.animating);
}

#[test]
fn thought_summary_takes_a_heading_or_the_first_sentence() {
    assert_eq!(
        thought_summary("**Planning the fix**\nThen more."),
        "Planning the fix"
    );
    assert_eq!(
        thought_summary("\n> I should read v1.2 first. Then edit."),
        "I should read v1.2 first."
    );
    assert_eq!(thought_summary("No full stop `here`"), "No full stop here");
}
