use misaki_rs::fallback::FallbackError;
use misaki_rs::{Fallback, G2P, Language};
use unicode_normalization::UnicodeNormalization;

/// Unknown words of at most this many letters are spelled out ("SQL", "cli").
const MAX_SPELLED_LETTERS: usize = 5;
/// misaki marks words it cannot pronounce with this character.
const UNKNOWN_MARK: char = '❓';

/// Misaki phoneme spelling of each letter's name (American English).
const LETTER_NAMES: [&str; 26] = [
    "ˈA",
    "bˈi",
    "sˈi",
    "dˈi",
    "ˈi",
    "ˈɛf",
    "ʤˈi",
    "ˈAʧ",
    "ˈI",
    "ʤˈA",
    "kˈA",
    "ˈɛl",
    "ˈɛm",
    "ˈɛn",
    "ˈO",
    "pˈi",
    "kjˈu",
    "ˈɑɹ",
    "ˈɛs",
    "tˈi",
    "jˈu",
    "vˈi",
    "dˈʌbᵊlju",
    "ˈɛks",
    "wˈI",
    "zˈi",
];

/// Fallback for words misaki's dictionaries do not know. Short letter runs are spelled
/// letter by letter; anything else is left unresolved and dropped by `clean`.
struct SpellOut;

impl Fallback for SpellOut {
    fn phonemize(&self, word: &str) -> Result<String, FallbackError> {
        spell(word).ok_or_else(|| FallbackError::NoPhonemes {
            word: word.to_string(),
        })
    }
}

pub(super) fn spell(word: &str) -> Option<String> {
    let letters: Vec<usize> = word
        .nfd()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| (c.to_ascii_lowercase() as u8 - b'a') as usize)
        .collect();
    if letters.is_empty() || letters.len() > MAX_SPELLED_LETTERS {
        return None;
    }
    Some(
        letters
            .iter()
            .map(|i| LETTER_NAMES[*i])
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// Removes unresolved-word markers and collapses whitespace.
pub(super) fn clean(phonemes: &str) -> String {
    phonemes
        .replace(UNKNOWN_MARK, " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) struct Phonemizer {
    us: Option<G2P>,
    gb: Option<G2P>,
}

impl Phonemizer {
    /// Builds the American lexicon; the British one too when `british` is set, so
    /// the first British synthesis does not build it under the engine lock.
    pub(super) fn new(british: bool) -> Self {
        Self {
            us: Some(Self::build(Language::EnglishUS)),
            gb: british.then(|| Self::build(Language::EnglishGB)),
        }
    }

    fn build(language: Language) -> G2P {
        G2P::with_fallback(language, Some(Box::new(SpellOut)))
    }

    /// `british` selects the British lexicon (voices starting with `b`).
    pub(super) fn phonemize(&mut self, text: &str, british: bool) -> Result<String, String> {
        let slot = if british { &mut self.gb } else { &mut self.us };
        let g2p = slot.get_or_insert_with(|| {
            Self::build(if british {
                Language::EnglishGB
            } else {
                Language::EnglishUS
            })
        });
        let (phonemes, _) = g2p.g2p(text).map_err(|e| e.to_string())?;
        Ok(clean(&phonemes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::tokens::token_id;

    #[test]
    fn letter_names_are_in_the_vocabulary() {
        for name in LETTER_NAMES {
            assert!(name.chars().all(|c| token_id(c).is_some()), "{name}");
        }
    }

    #[test]
    fn short_unknown_words_are_spelled_and_long_ones_dropped() {
        assert_eq!(spell("SQL").unwrap(), "ˈɛs kjˈu ˈɛl");
        assert_eq!(spell("a-b").unwrap(), "ˈA bˈi");
        assert!(spell("tokenizerx").is_none());
        assert!(spell("123").is_none());
        assert_eq!(spell("café"), spell("cafe"));
        assert_eq!(spell("Ñé").unwrap(), spell("ne").unwrap());
    }

    #[test]
    fn clean_drops_unknown_markers() {
        assert_eq!(clean("hə ❓ wˈɜɹld.  ❓"), "hə wˈɜɹld.");
    }

    #[test]
    fn known_and_unknown_words_end_to_end() {
        let mut p = Phonemizer::new(false);
        let known = p.phonemize("Hello world.", false).unwrap();
        assert!(known.contains('h') && known.ends_with('.'), "{known}");
        let mixed = p.phonemize("Run xqz now", false).unwrap();
        assert!(
            !mixed.contains(UNKNOWN_MARK) && !mixed.is_empty(),
            "{mixed}"
        );
        let british = p.phonemize("The water", true).unwrap();
        assert!(!british.is_empty());
    }
}
