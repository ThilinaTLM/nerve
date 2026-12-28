use super::*;

#[test]
fn rows_run_from_notes_to_lines_to_the_error() {
    let map = RowMap {
        retention: true,
        command: true,
        empty: false,
        lines: 2,
        error: true,
    };
    let rows: Vec<Row> = (0..map.count()).map(|ix| map.at(ix)).collect();
    assert_eq!(
        rows,
        [
            Row::Retention,
            Row::Command,
            Row::Line(0),
            Row::Line(1),
            Row::Error
        ]
    );
}

#[test]
fn an_empty_log_shows_its_note_only() {
    let map = RowMap {
        empty: true,
        ..RowMap::default()
    };
    assert_eq!(map.count(), 1);
    assert_eq!(map.at(0), Row::Empty);
    assert_eq!(RowMap::default().count(), 0);
}

fn keys(command: bool, lines: std::ops::Range<usize>) -> Vec<RowKey> {
    (command.then_some(RowKey::Command).into_iter())
        .chain(lines.map(|ix| RowKey::Line(ix.to_string())))
        .collect()
}

#[test]
fn only_the_rows_at_the_ends_are_replaced() {
    let changes = rows::changes;
    let old = keys(false, 10..20);
    assert_eq!(changes(&old, &old), []);
    assert_eq!(changes(&old, &keys(false, 10..22)), [(10..10, 2)]);
    // Paging back to the start also brings the command, and past the cap it
    // drops the newest lines.
    assert_eq!(changes(&old, &keys(true, 5..18)), [(8..10, 0), (0..0, 6)]);
    // New lines past the cap drop the oldest.
    assert_eq!(
        changes(&old, &keys(false, 14..23)),
        [(10..10, 3), (0..4, 0)]
    );
    // The command keeps its height when lines are added.
    assert_eq!(changes(&keys(true, 0..3), &keys(true, 0..4)), [(4..4, 1)]);
    assert_eq!(changes(&old, &keys(true, 50..52)), [(0..10, 3)]);
    assert_eq!(changes(&[], &keys(true, 0..2)), [(0..0, 3)]);
}

fn plain_run(len: usize) -> TextRun {
    TextRun {
        len,
        font: gpui::Font::default(),
        color: gpui::hsla(0., 0., 1., 1.),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

#[test]
fn underlining_a_link_splits_runs_at_its_edges() {
    let runs = underline_range(vec![plain_run(4), plain_run(6)], 2..7);
    let lens: Vec<usize> = runs.iter().map(|run| run.len).collect();
    let underlined: Vec<bool> = runs.iter().map(|run| run.underline.is_some()).collect();
    assert_eq!(lens, vec![2, 2, 3, 3]);
    assert_eq!(underlined, vec![false, true, true, false]);
}
