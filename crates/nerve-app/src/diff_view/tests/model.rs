use super::*;

fn model(old: &str, new: &str) -> DiffModel {
    DiffModel::new(old.into(), new.into()).unwrap()
}

fn numbered(n: usize) -> String {
    (1..=n).map(|i| format!("line {i}\n")).collect()
}

#[test]
fn counts_and_numbers_lines() {
    let m = model("a\nb\nc\n", "a\nB\nc\nd\n");
    assert_eq!((m.additions, m.deletions), (2, 1));
    let kinds: Vec<_> = m.lines.iter().map(|l| (l.kind, l.old, l.new)).collect();
    assert_eq!(
        kinds,
        vec![
            (LineKind::Context, Some(1), Some(1)),
            (LineKind::Removed, Some(2), None),
            (LineKind::Added, None, Some(2)),
            (LineKind::Context, Some(3), Some(3)),
            (LineKind::Added, None, Some(4)),
        ]
    );
    assert_eq!(m.text(&m.lines[1]), "b");
    assert_eq!(m.text(&m.lines[2]), "B");
}

#[test]
fn line_endings_are_trimmed() {
    let m = model("a\r\nb", "a\r\nb\n");
    assert_eq!(m.text(&m.lines[0]), "a");
    assert_eq!(m.text(&m.lines[1]), "b");
}

#[test]
fn identical_texts_have_no_changes() {
    assert!(!model("x\n", "x\n").has_changes());
    assert!(!model("", "").has_changes());
}

#[test]
fn folds_keep_a_margin_and_collapse_in_rows() {
    let old = numbered(30);
    let new = old.replace("line 15\n", "changed\n");
    let m = model(&old, &new);
    assert_eq!(m.folds(), vec![(0, 11), (19, 31)]);
    let folded = m.rows(Layout::Unified, &HashSet::new());
    assert!(matches!(folded[0], Row::Fold { from: 0, to: 11 }));
    assert_eq!(folded.len(), 2 + 2 * FOLD_MARGIN + 2);
    let open = m.rows(Layout::Unified, &HashSet::from([0, 19]));
    assert_eq!(open.len(), m.lines.len());
}

#[test]
fn short_unchanged_runs_do_not_fold() {
    let m = model("a\nb\nc\nd\ne\nf\n", "A\nb\nc\nd\ne\nF\n");
    assert!(m.folds().is_empty());
}

#[test]
fn split_pairs_removals_with_additions() {
    let m = model("a\nb\nc\n", "a\nX\nY\nZ\nc\n");
    let rows = m.rows(Layout::Split, &HashSet::new());
    assert_eq!(rows.len(), 5);
    assert!(matches!(rows[1], Row::Pair(Some(_), Some(_))));
    assert!(matches!(rows[2], Row::Pair(None, Some(_))));
    assert!(matches!(rows[4], Row::Pair(Some(a), Some(b)) if a == b));
}

#[test]
fn change_rows_start_each_run() {
    let m = model("a\nb\nc\nd\ne\n", "a\nB\nc\nd\nE\n");
    let rows = m.rows(Layout::Unified, &HashSet::new());
    // a, -b, +B, c, d, -e, +E
    assert_eq!(m.change_rows(&rows), vec![1, 5]);
}

#[test]
fn too_many_lines_gives_no_model() {
    assert!(DiffModel::new("x\n".repeat(MAX_LINES + 1), String::new()).is_none());
}

#[test]
fn line_spans_are_relative_to_the_line() {
    let spans: SyntaxSpans = vec![
        (0..3, SyntaxRole::Keyword),
        (6..9, SyntaxRole::String),
        (12..14, SyntaxRole::Number),
    ]
    .into();
    assert_eq!(
        line_spans(&spans, &(5..10)),
        vec![(1..4, SyntaxRole::String)]
    );
    assert!(line_spans(&spans, &(3..5)).is_empty());
}

#[test]
fn a_line_is_found_again_in_other_rows() {
    let old = numbered(30);
    let m = model(&old, &old.replace("line 15\n", "changed\n"));
    let folded = m.rows(Layout::Unified, &HashSet::new());
    // Line 5 is inside the first fold; 15 is the added line.
    assert_eq!(row_at(&folded, 5), 0);
    assert_eq!(folded[row_at(&folded, 15)], Row::Line(15));
    let split = m.rows(Layout::Split, &HashSet::new());
    assert_eq!(split[row_at(&split, 15)], Row::Pair(Some(14), Some(15)));
    assert_eq!(row_at(&[], 3), 0);
}
