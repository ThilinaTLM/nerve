use nerve_ui::selection::Pos;

use super::*;

#[test]
fn assembled_text_joins_selected_parts_of_lines() {
    let rows = [(2, "first line"), (3, "second line")];
    let range = Pos::new(2, 0, 6)..Pos::new(3, 0, 6);
    assert_eq!(assemble(&rows, &range), "line\nsecond");
}

#[test]
fn assembled_text_keeps_char_boundaries() {
    let rows = [(0, "a😀b\n")];
    let range = Pos::new(0, 0, 0)..Pos::new(0, 0, 99);
    assert_eq!(assemble(&rows, &range), "a😀b\n");
}
