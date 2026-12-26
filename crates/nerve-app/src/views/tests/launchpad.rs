use super::*;

#[test]
fn monogram_is_the_first_letter_or_digit_uppercased() {
    assert_eq!(monogram("nerve"), "N");
    assert_eq!(monogram("  _3d-viewer"), "3");
    assert_eq!(monogram("élan"), "É");
    assert_eq!(monogram("--"), "?");
}
