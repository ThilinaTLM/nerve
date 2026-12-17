use super::vocab::VOCAB;

/// Kokoro accepts at most 510 phoneme tokens per run (512 positions minus the two pad tokens).
pub(super) const MAX_TOKENS: usize = 510;
/// Passages are split at sentence ends above this size: attention cost and memory grow
/// quickly with length, and cancellation is only checked between chunks.
pub(super) const SOFT_CHUNK_TOKENS: usize = 200;
const _: () = assert!(SOFT_CHUNK_TOKENS <= MAX_TOKENS);

pub(super) fn token_id(c: char) -> Option<i64> {
    VOCAB.iter().find(|(v, _)| *v == c).map(|(_, id)| *id)
}

/// Maps phoneme characters to ids; characters outside the vocabulary are dropped.
pub(super) fn encode(phonemes: &str) -> Vec<i64> {
    phonemes.chars().filter_map(token_id).collect()
}

/// Splits a phoneme string into pieces of at most `max` tokens, preferring sentence
/// punctuation, then clause punctuation, then spaces, and only then a hard cut.
pub(super) fn chunk(phonemes: &str, max: usize) -> Vec<String> {
    let chars: Vec<char> = phonemes
        .chars()
        .filter(|c| token_id(*c).is_some())
        .collect();
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let end = if chars.len() - start <= max {
            chars.len() - start
        } else {
            let window = &chars[start..start + max];
            let cut = |set: &[char]| window.iter().rposition(|c| set.contains(c)).map(|i| i + 1);
            cut(&['.', '!', '?', '…', ';', ':'])
                .or_else(|| cut(&[',', '—', ')', '”']))
                .or_else(|| cut(&[' ']))
                .unwrap_or(max)
        };
        let piece: String = chars[start..start + end].iter().collect();
        let piece = piece.trim();
        if !piece.is_empty() {
            chunks.push(piece.to_string());
        }
        start += end;
    }
    chunks
}

#[cfg(test)]
#[path = "tests/tokens.rs"]
mod tests;
