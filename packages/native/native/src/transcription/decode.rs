//! Greedy decoding for Token-and-Duration Transducers (TDT).

/// Maximum tokens emitted on one encoder frame before it is skipped.
pub(crate) const MAX_TOKENS_PER_STEP: usize = 10;

/// What one joint evaluation returned.
pub(crate) struct JointOutput<S> {
    /// Token logits (`vocab_size`) followed by duration logits.
    pub logits: Vec<f32>,
    /// Decoder state after consuming the input token.
    pub state: S,
}

fn argmax(values: &[f32]) -> usize {
    let mut best = 0;
    for (i, v) in values.iter().enumerate() {
        if *v > values[best] {
            best = i;
        }
    }
    best
}

/// Walks the encoder frames. `joint(frame, previous_token, state)` evaluates the decoder and the
/// joint network. The decoder state advances only when a token (not blank) is emitted. Duration
/// `d` is the argmax of the logits after the first `vocab_size`: it skips `d` frames; a zero
/// duration keeps the frame (until blank or the per-frame token limit).
pub(crate) fn greedy<S>(
    frames: usize,
    vocab_size: usize,
    blank: usize,
    initial: S,
    cancelled: &dyn Fn() -> bool,
    mut joint: impl FnMut(usize, usize, &S) -> Result<JointOutput<S>, String>,
) -> Result<Vec<usize>, String> {
    let mut tokens: Vec<usize> = Vec::new();
    let mut state = initial;
    let mut previous = blank;
    let mut t = 0;
    let mut emitted = 0;
    while t < frames {
        if cancelled() {
            return Err("cancelled".into());
        }
        let out = joint(t, previous, &state)?;
        if out.logits.len() <= vocab_size {
            return Err("The decoder returned no duration logits".into());
        }
        let token = argmax(&out.logits[..vocab_size]);
        let duration = argmax(&out.logits[vocab_size..]);
        if token != blank {
            state = out.state;
            tokens.push(token);
            previous = token;
            emitted += 1;
        }
        if duration > 0 {
            t += duration;
            emitted = 0;
        } else if token == blank || emitted >= MAX_TOKENS_PER_STEP {
            t += 1;
            emitted = 0;
        }
    }
    Ok(tokens)
}

#[cfg(test)]
mod tests {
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
}
