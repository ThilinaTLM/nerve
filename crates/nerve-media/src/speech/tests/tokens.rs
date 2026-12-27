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
