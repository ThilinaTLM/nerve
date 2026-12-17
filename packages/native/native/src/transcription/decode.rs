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
#[path = "tests/decode.rs"]
mod tests;
