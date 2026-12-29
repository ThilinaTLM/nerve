use super::*;

/// A cell whose words are as many rems wide as they have letters.
fn cell(text: &str) -> Cell {
    text.split(' ')
        .map(|word| Word {
            width: word.len() as f32,
            space: 1.,
            ends_line: false,
        })
        .collect()
}

fn column(cells: &[&str]) -> Vec<Cell> {
    cells.iter().map(|text| cell(text)).collect()
}

fn lines(cells: &[Cell], width: f32) -> usize {
    cells.iter().map(|cell| wrap(cell, width).0).max().unwrap()
}

#[test]
fn wrapping_counts_lines_and_broken_words() {
    assert_eq!(wrap(&cell("aaa bbb ccc"), 7.), (2, 0));
    assert_eq!(wrap(&cell("aaa bbb ccc"), 11.), (1, 0));
    assert_eq!(wrap(&cell("aa bbbbbbbbbb"), 4.), (4, 1));
    assert_eq!(wrap(&[], 4.), (1, 0));
    let mut forced = cell("a b");
    forced[0].ends_line = true;
    assert_eq!(wrap(&forced, 9.), (2, 0));
}

#[test]
fn a_table_with_room_fills_the_width_on_single_lines() {
    let columns = [column(&["name", "one"]), column(&["value", "some words"])];
    let widths = solve(&columns, 40.);
    assert!((widths.iter().sum::<f32>() - 40.).abs() < 0.01);
    assert!(columns.iter().zip(&widths).all(|(c, w)| lines(c, *w) == 1));
}

#[test]
fn short_values_stay_whole_beside_long_text() {
    let text = "words that go on ".repeat(12);
    let columns = [
        column(&["in progress", "done"]),
        column(&[text.trim(), "x"]),
    ];
    let widths = solve(&columns, 60.);
    assert_eq!(lines(&columns[0], widths[0]), 1, "{widths:?}");
    assert!(widths[1] > 45.);
}

#[test]
fn a_long_hash_breaks_before_it_starves_the_text() {
    let hash = "f".repeat(64);
    let text = "words that go on ".repeat(12);
    let columns = [column(&[&hash]), column(&[text.trim()])];
    let widths = solve(&columns, 70.);
    let (hash, text) = (lines(&columns[0], widths[0]), lines(&columns[1], widths[1]));
    assert!(hash.abs_diff(text) <= 3, "{hash} and {text} lines");
}

#[test]
fn a_table_never_gets_wider_than_its_room() {
    let columns = vec![column(&["identifier"]); 12];
    for available in [0., 5., 30., 200.] {
        let widths = solve(&columns, available);
        assert!((widths.iter().sum::<f32>() - available).abs() < 0.01);
    }
    assert_eq!(solve(&[column(&[""]), column(&[""])], 10.), [5., 5.]);
}
