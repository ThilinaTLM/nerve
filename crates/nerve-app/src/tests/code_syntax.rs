use super::*;

const SOURCE: &str = "use std::fmt;\n\n/// Doc.\nfn main() {\n    let x = 1;\n    if x > 0 {\n        println!(\"hi\");\n    }\n}\n\nimpl Foo {\n    fn a(&self) {}\n}\n";

fn syntax(text: &str) -> TreeSitterSyntax {
    let mut syntax = TreeSitterSyntax::new("rust").unwrap();
    syntax.reset(&Rope::from(text));
    syntax
}

/// `(row, column)` of a byte offset.
fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset];
    let row = before.matches('\n').count();
    (row, offset - before.rfind('\n').map_or(0, |i| i + 1))
}

fn apply(syntax: &mut TreeSitterSyntax, old: &str, range: Range<usize>, with: &str) -> String {
    let new = format!("{}{with}{}", &old[..range.start], &old[range.end..]);
    let new_end = range.start + with.len();
    syntax.edit(
        TextEdit {
            start_byte: range.start,
            old_end_byte: range.end,
            new_end_byte: new_end,
            start: position(old, range.start),
            old_end: position(old, range.end),
            new_end: position(&new, new_end),
        },
        &Rope::from(new.as_str()),
    );
    new
}

#[test]
fn incremental_edits_highlight_like_a_fresh_parse() {
    let mut live = syntax(SOURCE);
    let mut text = SOURCE.to_string();
    // Insert a statement, delete a span, replace across lines.
    let at = text.find("let x").unwrap();
    text = apply(&mut live, &text, at..at, "let y = \"s\";\n    ");
    let at = text.find("if x").unwrap();
    text = apply(&mut live, &text, at..at + 5, "while");
    let at = text.find("impl").unwrap();
    text = apply(&mut live, &text, at..text.len(), "struct Foo;\n");
    let fresh = syntax(&text);
    assert_eq!(live.runs(0..text.len()), fresh.runs(0..text.len()));
    assert_eq!(
        live.folds(&Rope::from(text.as_str())),
        fresh.folds(&Rope::from(text.as_str()))
    );
}

#[test]
fn runs_use_the_transcript_roles() {
    let runs = syntax(SOURCE).runs(0..SOURCE.len());
    let role_of = |needle: &str| {
        let at = SOURCE.find(needle).unwrap();
        runs.iter()
            .find(|(r, _)| r.contains(&at))
            .map(|(_, role)| *role)
    };
    assert_eq!(role_of("fn main"), Some(SyntaxRole::Keyword));
    assert_eq!(role_of("/// Doc"), Some(SyntaxRole::Comment));
    assert_eq!(role_of("\"hi\""), Some(SyntaxRole::String));
}

#[test]
fn folds_are_blocks_with_a_visible_closing_line() {
    let folds = syntax(SOURCE).folds(&Rope::from(SOURCE));
    // fn main { .. } (lines 3..8), the if block (5..7), impl (10..12).
    assert!(folds.contains(&(3, 8)), "{folds:?}");
    assert!(folds.contains(&(5, 7)), "{folds:?}");
    assert!(folds.contains(&(10, 12)), "{folds:?}");
    // One range per start line.
    let mut starts: Vec<_> = folds.iter().map(|f| f.0).collect();
    starts.dedup();
    assert_eq!(starts.len(), folds.len());
}

#[test]
fn python_folds_start_at_the_def_line() {
    let text = "def f():\n    a = 1\n    return a\n\nx = 2\n";
    let mut python = TreeSitterSyntax::new("python").unwrap();
    python.reset(&Rope::from(text));
    assert!(python.folds(&Rope::from(text)).contains(&(0, 3)));
}
