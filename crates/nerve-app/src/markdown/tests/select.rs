use super::super::parse::parse;
use super::*;

/// The copy text of `from..to` of rendered... source offsets.
fn copy(source: &str, from: usize, to: usize) -> String {
    let blocks = parse(source, 0);
    let refs: Vec<&Block> = blocks.iter().collect();
    selected(source, &refs, &(from..to))
}

fn at(source: &str, needle: &str) -> usize {
    source.find(needle).unwrap()
}

#[test]
fn fully_selected_blocks_keep_their_markdown() {
    let source = "# Title\n\nSome **bold** text.\n\n- one\n- two\n";
    assert_eq!(
        copy(source, 0, source.len()),
        "# Title\n\nSome **bold** text.\n\n- one\n- two"
    );
}

#[test]
fn a_selection_that_starts_inside_a_mark_still_covers_the_block() {
    let source = "**Bold** rest.";
    // From the first character of the text (after `**`) to its last: the
    // block counts as fully selected and keeps its marks.
    assert_eq!(copy(source, 2, source.len()), "**Bold** rest.");
    // Without the last character it is a plain-text cut.
    assert_eq!(copy(source, 2, source.len() - 1), "Bold rest");
}

#[test]
fn partly_selected_blocks_give_plain_text() {
    let source = "First **bold** paragraph.\n\nSecond paragraph.";
    let from = at(source, "bold") + 1;
    let to = at(source, "Second") + "Second".len();
    // The first block is cut: plain text without its marks; the second too.
    assert_eq!(copy(source, from, to), "old paragraph.\n\nSecond");
}

#[test]
fn a_block_between_the_ends_is_whole() {
    let source = "alpha beta\n\n```rust\nlet x = 1;\n```\n\ngamma delta";
    let from = at(source, "beta");
    let to = at(source, "gamma") + 5;
    assert_eq!(
        copy(source, from, to),
        "beta\n\n```rust\nlet x = 1;\n```\n\ngamma"
    );
}

#[test]
fn part_of_a_code_block_is_plain() {
    let source = "```rust\nlet x = 1;\nlet y = 2;\n```";
    let from = at(source, "x = 1");
    let to = at(source, "y = 2");
    assert_eq!(copy(source, from, to), "x = 1;\nlet ");
}

#[test]
fn partly_selected_list_items_are_lines() {
    let source = "- one\n- two\n- three\n";
    let from = at(source, "ne");
    let to = at(source, "thr");
    // The second item is covered entirely, so it keeps its marker.
    assert_eq!(copy(source, from, to), "ne\n- two");
}

#[test]
fn nested_blocks_use_their_own_extent() {
    let source = "> quoted text\n\nafter";
    let from = at(source, "quoted");
    // The quote's text is fully covered although its `> ` is not.
    assert_eq!(copy(source, from, source.len()), "> quoted text\n\nafter");
}

#[test]
fn a_range_in_marks_only_copies_nothing() {
    let source = "a **b** c";
    assert_eq!(copy(source, at(source, "**b"), at(source, "**b") + 2), "");
}

#[test]
fn table_cells_are_tab_separated_lines() {
    let source = "| a | b |\n|---|---|\n| c | d |\n";
    let from = at(source, "b");
    let to = at(source, "d") + 1;
    assert_eq!(copy(source, from, to), "b\nc\td");
}

#[test]
fn inline_code_and_entities_map_through_the_source() {
    let source = "use `a_b` &amp; more";
    // Part of the code span and the entity.
    let from = at(source, "a_b") + 1;
    assert_eq!(copy(source, from, source.len()), "_b & more");
}

#[test]
fn an_item_with_a_nested_list_copies_its_own_line() {
    let source = "1. one\n2. **two** x\n   - a\n   - b\n\nafter";
    let from = at(source, "two");
    let to = at(source, " x") + 2;
    assert_eq!(copy(source, from, to), "2. **two** x");
    let nested = at(source, "a\n");
    assert_eq!(copy(source, nested, nested + 1), "- a");
}
