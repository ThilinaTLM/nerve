use super::*;

fn vocab() -> Vocab {
    Vocab::parse("<unk> 0\n▁hello 1\n▁wor 2\nld 3\n, 4\n<blk> 5\n").unwrap()
}

#[test]
fn pieces_join_and_word_starts_become_spaces() {
    let v = vocab();
    assert_eq!(v.detokenize(&[1, 4, 2, 3]), "hello, world");
    assert_eq!(v.detokenize(&[3, 3]), "ldld");
}

#[test]
fn blank_unknown_and_out_of_range_ids_are_dropped() {
    let v = vocab();
    assert_eq!(v.detokenize(&[5, 0, 1, 99]), "hello");
    assert_eq!(v.blank, 5);
    assert_eq!(v.len(), 6);
}

#[test]
fn a_vocabulary_without_blank_is_rejected() {
    assert!(Vocab::parse("a 0\nb 1\n").is_err());
    assert!(Vocab::parse("").is_err());
    assert!(Vocab::parse("a 7\n<blk> 1\n").is_err());
}

#[test]
fn duplicate_and_out_of_range_ids_are_rejected() {
    let dup = Vocab::parse("a 0\nb 0\n<blk> 2\n").err().unwrap();
    assert!(dup.contains("repeats token id 0"), "{dup}");
    let gap = Vocab::parse("a 0\nb 3\n<blk> 1\n").err().unwrap();
    assert!(
        gap.contains("token id 3") && gap.contains("contiguous"),
        "{gap}"
    );
    assert!(Vocab::parse("a 0\n<blk> 1\n").is_ok());
}
