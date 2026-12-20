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
    assert_eq!(map.line_start(), 2);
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
