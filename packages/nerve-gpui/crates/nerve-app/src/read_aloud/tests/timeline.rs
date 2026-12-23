use super::*;

#[test]
fn sentences_follow_each_other_on_the_audio_clock() {
    let mut timeline = Timeline::default();
    assert_eq!(timeline.at(0.), None);
    for (seconds, piece, range) in [(1.5, 0, 0..4), (0.5, 0, 5..9), (2., 1, 0..3)] {
        let range = Some(range);
        timeline.push(seconds, Spoken { piece, range });
    }
    let at = |position| {
        let spoken = timeline.at(position).unwrap();
        (spoken.piece, spoken.range.clone().unwrap().start)
    };
    assert_eq!(at(0.), (0, 0));
    assert_eq!(at(1.4), (0, 0));
    assert_eq!(at(1.5), (0, 5));
    assert_eq!(at(9.), (1, 0));
    assert!(!timeline.started(1, 1.9));
    assert!(timeline.started(1, 2.));
    assert!(timeline.started(2, 0.), "no audio: nothing to wait for");
}
