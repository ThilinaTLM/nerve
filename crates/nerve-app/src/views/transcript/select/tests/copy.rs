use super::*;

fn source(row: usize, slot: u32, text: &str, markdown: bool) -> Source {
    Source {
        row,
        slot,
        text: text.into(),
        kind: if markdown {
            SourceKind::Markdown
        } else {
            SourceKind::Plain
        },
        tight: false,
    }
}

fn pos(row: usize, slot: u32, at: usize) -> Pos {
    Pos::new(row, slot, at)
}

#[test]
fn rows_are_joined_by_a_blank_line() {
    let sources = [
        source(0, 0, "How do I list files?", false),
        source(1, 0, "Use `ls`.\n\nOr `find`.", true),
    ];
    // From "list" in the question to the end of the first paragraph.
    let range = pos(0, 0, 9)..pos(1, 0, 9);
    assert_eq!(assemble(&sources, &range), "list files?\n\nUse `ls`.");
}

#[test]
fn rows_between_the_ends_copy_whole() {
    let sources = [
        source(0, 0, "first", false),
        source(1, 0, "**second**", true),
        source(2, 0, "third", false),
    ];
    let range = pos(0, 0, 2)..pos(2, 0, 3);
    assert_eq!(assemble(&sources, &range), "rst\n\n**second**\n\nthi");
}

#[test]
fn a_range_ending_at_the_start_of_a_text_leaves_it_out() {
    let sources = [source(0, 0, "abc", false), source(1, 0, "def", false)];
    let range = pos(0, 0, 1)..pos(1, 0, 0);
    assert_eq!(assemble(&sources, &range), "bc");
}

#[test]
fn reasoning_steps_are_separate_slots() {
    let sources = [
        source(3, 0, "Step one.", true),
        source(3, 1, "Step two.", true),
    ];
    let range = pos(3, 0, 5)..pos(3, 1, 4);
    assert_eq!(assemble(&sources, &range), "one.\n\nStep");
}

#[test]
fn offsets_inside_a_character_move_to_a_boundary() {
    let sources = [source(0, 0, "aéb", false)];
    assert_eq!(assemble(&sources, &(pos(0, 0, 2)..pos(0, 0, 4))), "éb");
}

#[test]
fn blank_lines_are_trimmed_like_the_web() {
    assert_eq!(trim_blank_lines("\n\na  \n\n\n\nb\nc\n\n"), "a\n\nb\nc");
    assert_eq!(trim_blank_lines(""), "");
}

#[test]
fn a_card_copies_the_part_it_shows() {
    // The last two lines of a longer output, whose first word is clipped, then two paths listed below.
    let shown = "tail one\ntail two";
    let output = Source {
        kind: SourceKind::Shown(SourceMap::identity(shown.len(), 100), 5..shown.len()),
        ..source(1, 0, shown, false)
    };
    let path = |slot, text, tight| Source {
        tight,
        ..source(1, slot, text, false)
    };
    let sources = [
        source(0, 0, "Look at this", false),
        output,
        path(1, "src/a.rs", false),
        path(2, "src/b.rs", true),
    ];
    let range = pos(0, 0, 8)..pos(1, 2, 8);
    assert_eq!(
        assemble(&sources, &range),
        "this\n\none\ntail two\n\nsrc/a.rs\nsrc/b.rs"
    );
    let range = pos(1, 0, 105)..pos(1, 0, 113);
    assert_eq!(assemble(&sources, &range), "one\ntail");
}
