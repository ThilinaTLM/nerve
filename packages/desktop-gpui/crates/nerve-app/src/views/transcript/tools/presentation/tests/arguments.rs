use serde_json::{Value, json};

use super::*;

fn source(args: Value) -> ArgSource {
    ArgSource::new(args.as_object(), None, &Value::Null)
}

fn streamed(text: &str) -> ArgSource {
    ArgSource::new(None, Some(text), &Value::Null)
}

#[test]
fn bash_shows_one_line_commands_in_the_header_and_longer_ones_as_a_section() {
    let one = present_arguments(
        "bash",
        ToolKind::Core,
        &source(json!({ "command": "ls -la" })),
        Stage::Completed,
        "/w",
    );
    assert_eq!(one.primary.unwrap().text, "ls -la");
    assert!(one.body.is_none());

    let multi = present_arguments(
        "bash",
        ToolKind::Core,
        &source(json!({ "command": "a\nb", "timeout": 30, "cwd": "/x" })),
        Stage::Completed,
        "/w",
    );
    assert_eq!(multi.primary.unwrap().text, "inline command");
    assert!(matches!(
        multi.body,
        ArgBody::Code {
            label: Some("Command"),
            language: Language::Bash,
            ..
        }
    ));
    let keys: Vec<&str> = multi.secondary.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, ["cwd", "timeout"]);

    let long = "x".repeat(600);
    let body = present_arguments(
        "bash",
        ToolKind::Core,
        &source(json!({ "command": long })),
        Stage::Completed,
        "/w",
    )
    .body;
    assert!(!body.is_none(), "a long single line still gets its section");
}

#[test]
fn drafting_keeps_a_longer_window_of_content_than_settled_calls() {
    let content = (0..30)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let lines = |stage| {
        let p = present_arguments(
            "write",
            ToolKind::Core,
            &source(json!({ "path": "a", "content": content })),
            stage,
            "",
        );
        let ArgBody::Code { text, .. } = p.body else {
            panic!()
        };
        text.lines().count()
    };
    assert_eq!(lines(Stage::Drafting), 10);
    assert_eq!(lines(Stage::Completed), 6);
}

#[test]
fn edit_counts_additions_and_deletions_from_the_streamed_edits() {
    let p = present_arguments(
        "edit",
        ToolKind::Core,
        &streamed(
            r#"{"path":"/w/a.ts","edits":[{"oldText":"a\nb","newText":"c"},{"oldText":"x","newText":"y\nz"#,
        ),
        Stage::Drafting,
        "/w",
    );
    assert_eq!(p.primary.as_ref().unwrap().text, "a.ts");
    let chips: Vec<&str> = p.secondary.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(chips, ["+3", "−3"]);
    let ArgBody::DiffSections { sections, .. } = p.body else {
        panic!()
    };
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0].text.as_deref(), Some("-a\n-b\n+c"));
    assert_eq!(sections[1].text.as_deref(), Some("-x\n+y\n+z"));
}

#[test]
fn paths_show_relative_to_the_working_directory() {
    let p = present_arguments(
        "read",
        ToolKind::Core,
        &source(json!({ "path": "/w/src/a.rs", "offset": 5 })),
        Stage::Completed,
        "/w",
    );
    let primary = p.primary.unwrap();
    assert_eq!(
        (primary.text.as_str(), primary.open_path.as_deref()),
        ("src/a.rs", Some("/w/src/a.rs"))
    );
    assert_eq!(p.secondary[0].text, "lines 5");
}

#[test]
fn search_tools_chip_only_non_default_options() {
    let grep = present_arguments(
        "grep",
        ToolKind::Core,
        &source(
            json!({ "pattern": "todo", "glob": "*.rs", "ignoreCase": true, "context": 2, "limit": 100 }),
        ),
        Stage::Completed,
        "/w",
    );
    let texts: Vec<&str> = grep.secondary.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["glob *.rs", "ignore case", "context 2"]);
    let ls = present_arguments(
        "ls",
        ToolKind::Core,
        &source(json!({ "limit": 500 })),
        Stage::Completed,
        "/w",
    );
    assert_eq!(ls.primary.unwrap().text, ".");
    assert!(ls.secondary.is_empty());
}

#[test]
fn approval_lists_the_arguments() {
    let p = present_arguments(
        "web_fetch",
        ToolKind::Core,
        &source(json!({ "url": "https://a.test" })),
        Stage::Approval,
        "",
    );
    let ArgBody::KeyValues(items) = p.body else {
        panic!()
    };
    assert_eq!(items[0].label, "Destination");
    assert_eq!(items[1].value, "convert to readable text");
}

#[test]
fn unknown_tools_flag_themselves_only_once_recorded() {
    let src = source(json!({ "target": "alpha" }));
    assert!(
        present_arguments("mystery", ToolKind::Unknown, &src, Stage::Executing, "")
            .secondary
            .is_empty()
    );
    assert_eq!(
        present_arguments("mystery", ToolKind::Unknown, &src, Stage::Completed, "").secondary[0]
            .text,
        "recorded tool"
    );
}
