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
mod tests {
    use super::*;

    #[test]
    fn vocabulary_matches_the_kokoro_config() {
        assert_eq!(VOCAB.len(), 114);
        assert_eq!(token_id(' '), Some(16));
        assert_eq!(token_id('.'), Some(4));
        assert_eq!(token_id('ˈ'), Some(156));
        assert_eq!(token_id('A'), Some(24));
        assert_eq!(token_id('ᵻ'), Some(177));
        assert_eq!(token_id('\u{ab67}'), Some(23));
        assert_eq!(token_id('Z'), None);
        assert!(VOCAB.iter().all(|(_, id)| (1..178).contains(id)));
    }

    #[test]
    fn encode_drops_characters_outside_the_vocabulary() {
        assert_eq!(encode("hə😀lˈO"), vec![50, 83, 54, 157 - 1, 31]);
    }

    #[test]
    fn short_input_is_one_chunk() {
        assert_eq!(chunk("hˈɛlO wˈɜɹld.", 510), vec!["hˈɛlO wˈɜɹld."]);
        assert!(chunk("  ", 510).is_empty());
    }

    #[test]
    fn chunks_respect_the_limit_and_prefer_sentence_ends() {
        let text = "aaaa bbbb. cccc dddd, eeee ffff kkkk";
        let chunks = chunk(text, 12);
        assert!(chunks.iter().all(|c| c.chars().count() <= 12));
        assert_eq!(chunks[0], "aaaa bbbb.");
        assert_eq!(
            chunks.join(" "),
            "aaaa bbbb. cccc dddd, eeee ffff kkkk",
            "{chunks:?}"
        );
    }

    #[test]
    fn a_long_word_is_cut_hard() {
        let chunks = chunk(&"a".repeat(1100), 510);
        assert_eq!(
            chunks.iter().map(|c| c.len()).collect::<Vec<_>>(),
            vec![510, 510, 80]
        );
    }
}
