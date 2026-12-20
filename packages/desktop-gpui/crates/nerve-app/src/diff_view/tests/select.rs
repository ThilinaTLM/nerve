use super::*;

#[test]
fn copies_the_selected_part_of_each_row_without_markers() {
    let rows = [(2, "let a = 1;"), (3, ""), (4, "let b = 2;"), (5, "tail")];
    let range = Pos::new(2, 0, 4)..Pos::new(4, 0, 7);
    assert_eq!(assemble(&rows, &range), "a = 1;\n\nlet b =");
}

#[test]
fn clamps_to_char_boundaries() {
    let rows = [(0, "héllo")];
    let range = Pos::new(0, 0, 2)..Pos::new(0, 0, 4);
    assert_eq!(assemble(&rows, &range), "él");
}
