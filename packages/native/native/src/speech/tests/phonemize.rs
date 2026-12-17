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
