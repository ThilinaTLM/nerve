use super::*;

fn atom(range: Range<usize>, label: &str) -> Atom {
    Atom {
        range,
        label: label.to_string().into(),
        icon: IconName::File,
        icon_color: TextColor::Muted,
        title: None,
        live: None,
    }
}

#[test]
fn display_replaces_atoms_with_chip_text_and_maps_offsets_both_ways() {
    let text = "see @/tmp/a.png now";
    let atoms = vec![atom(4..15, "a.png")];
    let (display, map) = DisplayMap::build(text, &atoms, &[9]);
    let chip = NBSP.to_string().repeat(9);
    assert_eq!(display, format!("see {chip} now"));
    // Before, at the edges of and after the atom.
    assert_eq!(map.to_display(2), 2);
    assert_eq!(map.to_display(4), 4);
    assert_eq!(map.to_display(15), 4 + chip.len());
    assert_eq!(map.to_display(17), 4 + chip.len() + 2);
    assert_eq!(map.to_buffer(4 + chip.len() + 2), 17);
    // Inside the chip: the nearer edge.
    assert_eq!(map.to_buffer(5), 4);
    assert_eq!(map.to_buffer(4 + chip.len() - 1), 15);
}

#[test]
fn a_long_label_loses_its_middle() {
    assert_eq!(shorten("shot.png", 8), "shot.png");
    assert_eq!(shorten("a-very-long-name.png", 8), "a-ve….png");
}

#[test]
fn edits_shift_keep_or_drop_atoms() {
    let mut atoms = vec![atom(0..5, "a"), atom(10..15, "b")];
    // Typing right after the first atom keeps it and shifts the second.
    map_through_edit(&mut atoms, &(5..5), 2);
    assert_eq!(atoms[0].range, 0..5);
    assert_eq!(atoms[1].range, 12..17);
    // Inserting right before an atom shifts it.
    map_through_edit(&mut atoms, &(12..12), 1);
    assert_eq!(atoms[1].range, 13..18);
    // Editing inside an atom drops it.
    map_through_edit(&mut atoms, &(2..3), 0);
    assert_eq!(atoms.len(), 1);
    assert_eq!(atoms[0].range, 12..17);
}

#[test]
fn sanitize_drops_invalid_and_overlapping_atoms() {
    let text = "héllo world";
    let atoms = sanitize(
        text,
        vec![
            atom(6..11, "b"),
            atom(0..2, "split é"),
            atom(0..6, "a"),
            atom(4..8, "overlap"),
        ],
    );
    let ranges: Vec<_> = atoms.iter().map(|a| a.range.clone()).collect();
    assert_eq!(ranges, vec![0..6, 6..11]);
}

#[test]
fn token_span_widens_to_whitespace() {
    let text = "look @src/a.rs here";
    assert_eq!(token_span(text, 7..9), 5..14);
    assert_eq!(token_span(text, 0..0), 0..4);
}

#[test]
fn highlights_skip_atoms() {
    let text = "ab @x.rs cd";
    let atoms = vec![atom(3..8, "x.rs")];
    let (_, map) = DisplayMap::build(text, &atoms, &[4]);
    let parts = map.ranges_outside_atoms(&(0..11));
    let chip = 4 * NBSP.len_utf8();
    assert_eq!(parts, vec![0..3, 3 + chip..3 + chip + 3]);
}

#[test]
fn the_caret_steps_over_atoms_whole() {
    // "a @x.rs b": the atom is 2..7.
    let atoms = vec![atom(2..7, "x.rs")];
    // Backspace / Left from the atom's end lands on its start.
    assert_eq!(previous_stop(&atoms, 7, 6), 2);
    // Delete / Right from its start lands on its end.
    assert_eq!(next_stop(&atoms, 2, 3), 7);
    // Elsewhere, the plain grapheme step.
    assert_eq!(previous_stop(&atoms, 9, 8), 8);
    assert_eq!(next_stop(&atoms, 7, 8), 8);
}

#[test]
fn ranges_widen_to_whole_atoms() {
    let atoms = vec![atom(2..7, "x.rs")];
    assert_eq!(snap_out(&atoms, 4..4), 2..7);
    assert_eq!(snap_out(&atoms, 0..4), 0..7);
    assert_eq!(snap_out(&atoms, 5..9), 2..9);
    assert_eq!(snap_out(&atoms, 7..9), 7..9);
}

#[test]
fn empty_atom_is_a_chip_between_characters() {
    let chip = Atom {
        range: 2..2,
        label: "Listening".into(),
        icon: IconName::Mic,
        icon_color: TextColor::Default,
        title: None,
        live: None,
    };
    let (display, map) = DisplayMap::build("abcd", &[chip], &[6]);
    let width = display.len() - 4;
    assert_eq!(&display[..2], "ab");
    assert!(display.ends_with("cd"));
    assert_eq!(map.to_display(1), 1);
    assert_eq!(map.to_display(2), 2 + width);
    assert_eq!(map.to_buffer(2 + width), 2);
    assert_eq!(map.to_buffer(3 + width), 3);
}

#[test]
fn a_masked_field_shows_a_bullet_per_character_and_maps_both_ways() {
    let (display, map) = DisplayMap::masked("aé1");
    assert_eq!(display, "•••");
    for (text, shown) in [(0, 0), (1, 3), (3, 6), (4, 9)] {
        assert_eq!(map.to_display(text), shown);
        assert_eq!(map.to_buffer(shown), text);
    }
}
