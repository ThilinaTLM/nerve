use serde_json::json;

use super::*;

const NOTICE: &str =
    "[Showing lines 1-2 and 9-10 of 10; 71.2 KB omitted. Full output: /home/a/files/output.txt]";

fn output(text: &str) -> Output {
    Output::new(text, Format::Terminal, Numbers::Process, |path| {
        path == "/home/a/files/output.txt"
    })
}

fn numbers(lines: &Lines) -> Vec<Option<usize>> {
    lines.numbers.clone()
}

#[test]
fn a_cut_output_is_numbered_as_the_whole_one_around_the_gap() {
    let text = format!("exit 0\none\ntwo\n…\nnine\nten\n{NOTICE}");
    let output = output(&text);
    let cut = output.cut.clone().unwrap();
    assert_eq!((cut.head, cut.tail_start, cut.total), (2, 9, 10));
    assert_eq!((cut.hidden(), cut.seen()), (6, 4));
    assert_eq!(cut.path.as_deref(), Some("/home/a/files/output.txt"));
    // The status line is not a line of the output.
    assert_eq!(numbers(&output.before), [None, Some(1), Some(2)]);
    let after = output.after.as_ref().unwrap();
    assert_eq!(numbers(after), [Some(9), Some(10)]);
    assert_eq!(after.line(0), "nine");
    assert_eq!(output.summary(), "10 lines · the agent saw 4");

    let file: String = (1..=10).map(|n| format!("line {n}\n")).collect();
    let hidden = hidden_lines(&file, &cut, Format::Terminal);
    assert_eq!(hidden.len(), 6);
    assert_eq!((hidden.line(0), hidden.numbers[0]), ("line 3", Some(3)));
    assert_eq!((hidden.line(5), hidden.numbers[5]), ("line 8", Some(8)));
}

#[test]
fn a_cut_at_one_end_leaves_the_other_part_whole() {
    let tail = output("exit 1\nnine\nten\n[Showing lines 9-10 of 10; 1 KB omitted.]");
    assert_eq!(tail.cut.as_ref().unwrap().head, 0);
    assert_eq!(tail.cut.as_ref().unwrap().path, None);
    assert_eq!(numbers(&tail.before), [None]);
    assert_eq!(tail.after.unwrap().line(1), "ten");

    let head = output(
        "one\ntwo\n[Showing lines 1-2 of 10; 1 KB omitted. Full output: stdout: /a; stderr: /b]",
    );
    assert_eq!(numbers(&head.before), [Some(1), Some(2)]);
    assert!(head.after.is_none());
    // Two files have no common numbering to show the hidden lines with.
    assert_eq!(head.cut.unwrap().path, None);
}

#[test]
fn text_that_only_looks_like_a_notice_stays_text() {
    for text in [
        "a\n[Showing lines of code]",
        "a\n[Long lines shortened.]",
        "a\n[Showing lines 1-9 and 3-4 of 5; 1 KB omitted.]",
        // Printed by the command: the file is of another call.
        "a\n[Showing lines 1-2 of 10; 1 KB omitted. Full output: /home/b/output.txt]",
    ] {
        let output = output(text);
        assert!(output.cut.is_none(), "{text}");
        assert_eq!(output.before.len(), 2);
    }
}

#[test]
fn characters_without_a_glyph_never_reach_the_text() {
    let code = Lines::new("\u{1b}[32mok\u{1b}[0m\u{7}\tx\r\ny\0", Format::Code(None));
    // The bell takes a space, so that colour ranges stay right.
    assert_eq!(code.text, "ok     x\ny");
    let terminal = Lines::new("a\n\u{1b}[32mok\nyes\u{1b}[0m\u{7}!", Format::Terminal);
    assert_eq!(terminal.text, "a\nok\nyes !");
    // A colour goes on over the end of a line.
    let on = |ix: usize| {
        let spans = spans_on(&terminal.styles, &terminal.ranges[ix]);
        spans.first().map(|(range, _)| range.clone())
    };
    assert_eq!((on(0), on(1), on(2)), (None, Some(0..2), Some(0..3)));
}

#[test]
fn an_uncut_output_is_numbered_without_its_status() {
    let run = output("one\ntwo\nexit 0");
    assert_eq!(numbers(&run.before), [Some(1), Some(2), None]);
    assert_eq!(output("exit 0").summary(), "");
    assert_eq!(output("one\n\nexit 0").summary(), "1 line");
    assert_eq!(run.summary(), "2 lines");
    let file = Output::new(
        "a\nb\n\nLines 7-8 of 20",
        Format::Code(None),
        Numbers::File { first: 7, count: 2 },
        |_| false,
    );
    assert_eq!(numbers(&file.before), [Some(7), Some(8), None, None]);
}

#[test]
fn a_diff_shows_the_line_numbers_of_its_side() {
    let diff = Lines::new("@@ -10,3 +10,4 @@\n a\n-b\n+c\n+d\n e", Format::Diff);
    assert_eq!(
        numbers(&diff),
        [None, Some(10), Some(11), Some(11), Some(12), Some(13)]
    );
}

#[test]
fn arguments_read_as_names_and_values() {
    let arguments = json!({
        "path": "a", "limit": 5, "paths": ["x", "y"], "tasks": [{"name": "one\ntwo"}],
    });
    let fields = fields(arguments.as_object().unwrap(), &["path"]);
    let find = |name: &str| (fields.iter().find(|f| f.name == name)).map(|f| f.value.as_str());
    assert_eq!(find("path"), None);
    assert_eq!(find("limit"), Some("5"));
    assert_eq!(find("paths"), Some("x, y"));
    // A nested value reads as names and values too, not as escaped JSON.
    let nested: Vec<_> = (fields
        .iter()
        .map(|f| (f.depth, f.name.as_str(), f.value.as_str())))
    .skip_while(|f| f.1 != "tasks")
    .take(3)
    .collect();
    assert_eq!(
        nested,
        [(0, "tasks", ""), (1, "1", ""), (2, "name", "one\ntwo")]
    );
}

#[test]
fn only_the_rows_that_differ_are_replaced() {
    let rows = |hidden: usize| {
        let mut rows = vec![Row::Heading, Row::Cut];
        rows.extend((0..hidden).map(|ix| Row::Line(Part::Hidden, ix)));
        rows.push(Row::Line(Part::After, 0));
        rows
    };
    assert_eq!(changed(&rows(0), &rows(0)), None);
    assert_eq!(changed(&rows(0), &rows(3)), Some((2..2, 3)));
    assert_eq!(changed(&rows(3), &rows(0)), Some((2..5, 0)));
}

#[test]
fn only_compact_json_lines_are_indented_and_keep_their_text() {
    assert_eq!(
        indent_json_lines("got\n{\"a\":1.50,\"b\":[],\"c\":\"x,y\"}").unwrap(),
        "got\n{\n  \"a\": 1.50,\n  \"b\": [],\n  \"c\": \"x,y\"\n}"
    );
    assert_eq!(indent_json_lines("{ \"a\": 1 }\n[1,\n{}"), None);
}
