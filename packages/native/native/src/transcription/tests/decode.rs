use super::*;

const V: usize = 4; // tokens 0..=2, blank 3
const BLANK: usize = 3;

/// Logits that pick `token` and `duration` (durations 0..=2).
fn pick(token: usize, duration: usize) -> Vec<f32> {
    let mut l = vec![0.0; V + 3];
    l[token] = 1.0;
    l[V + duration] = 1.0;
    l
}

fn run(script: Vec<Vec<f32>>, frames: usize) -> (Vec<usize>, Vec<(usize, usize)>) {
    let mut calls = Vec::new();
    let mut i = 0;
    let out = greedy(frames, V, BLANK, 0usize, &|| false, |t, prev, state| {
        calls.push((t, prev));
        let logits = script[i.min(script.len() - 1)].clone();
        i += 1;
        Ok(JointOutput {
            logits,
            state: state + 1,
        })
    })
    .unwrap();
    (out, calls)
}

#[test]
fn blank_advances_one_frame() {
    let (tokens, calls) = run(vec![pick(BLANK, 0)], 3);
    assert!(tokens.is_empty());
    assert_eq!(calls, vec![(0, BLANK), (1, BLANK), (2, BLANK)]);
}

#[test]
fn token_duration_skips_frames_and_feeds_the_next_step() {
    let (tokens, calls) = run(vec![pick(1, 2), pick(2, 1), pick(BLANK, 1)], 4);
    assert_eq!(tokens, vec![1, 2]);
    assert_eq!(calls, vec![(0, BLANK), (2, 1), (3, 2)]);
}

#[test]
fn zero_duration_stays_on_the_frame_up_to_the_limit() {
    let (tokens, calls) = run(vec![pick(1, 0)], 1);
    assert_eq!(tokens.len(), MAX_TOKENS_PER_STEP);
    assert_eq!(calls.len(), MAX_TOKENS_PER_STEP);
    assert!(calls.iter().all(|(t, _)| *t == 0));
}

#[test]
fn blank_does_not_advance_the_decoder_state() {
    let mut states = Vec::new();
    greedy(3, V, BLANK, 0usize, &|| false, |t, _, state| {
        states.push(*state);
        Ok(JointOutput {
            logits: if t == 0 { pick(1, 1) } else { pick(BLANK, 1) },
            state: state + 1,
        })
    })
    .unwrap();
    assert_eq!(states, vec![0, 1, 1]);
}

#[test]
fn cancellation_stops_decoding() {
    let result = greedy(5, V, BLANK, (), &|| true, |_, _, _| unreachable!());
    assert_eq!(result.unwrap_err(), "cancelled");
}
