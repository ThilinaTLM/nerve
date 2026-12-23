use super::*;

#[test]
fn clamp_marks_cut_text() {
    assert_eq!(clamp_lines("a\nb\nc", 2), "a\nb\n…");
    assert_eq!(clamp_lines("a\nb", 2), "a\nb");
}
