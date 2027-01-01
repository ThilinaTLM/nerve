//! The fold summary, preview and chip label (`tool-fold.test.ts`).

use serde_json::{Value, json};

use super::*;
use crate::transcript::rows::{LiveOutput, ToolKey, ToolStatus};

fn at(second: u32) -> Option<String> {
    Some(format!("2026-12-08T10:00:{second:02}.000Z"))
}

fn call(id: &str, name: &str, args: Value, result: Value, start: u32, end: u32) -> Rc<Row> {
    let key = ToolKey::Provider(id.into());
    Rc::new(Row {
        key: RowKey::Tool(key.clone()),
        version: 1,
        kind: RowKind::Tool(Box::new(ToolRow {
            outcome_unknown: false,
            key,
            record_id: Some(id.into()),
            name: name.into(),
            arguments: args.as_object().cloned().unwrap_or_default(),
            partial_args: None,
            status: ToolStatus::Completed,
            args_preview: args,
            result_preview: result,
            overflow: None,
            live_output: LiveOutput::default(),
            interaction: None,
            supervising: false,
            supervision: None,
            started_at: at(start),
            finished_at: at(end),
        })),
    })
}

#[test]
fn a_fold_summarizes_its_calls_failures_and_wall_time() {
    let members = [
        call(
            "c1",
            "read",
            json!({ "path": "src/c1.ts" }),
            Value::Null,
            2,
            4,
        ),
        call(
            "c2",
            "bash",
            json!({ "command": "pnpm test\n--watch" }),
            json!({ "exitCode": 1, "content": "fail" }),
            5,
            12,
        ),
        call("c3", "grep", json!({ "pattern": "x" }), Value::Null, 0, 1),
    ];
    let (facts, preview) = summarize(&members, "/project");
    assert_eq!(
        facts,
        FoldFacts {
            tools: 3,
            failures: 1,
            duration_ms: 12_000,
        }
    );
    assert_eq!(facts.duration(), "12s");
    assert_eq!(preview.commands, ["pnpm test"]);
    assert_eq!(preview.others, ["1 read", "1 search"]);
}

#[test]
fn the_preview_adds_up_edits_per_file() {
    let edit = |id: &str| {
        call(
            id,
            "edit",
            json!({ "path": "src/a.rs", "edits": [{ "oldText": "a", "newText": "b" }] }),
            Value::Null,
            0,
            1,
        )
    };
    let members = [
        edit("e1"),
        edit("e2"),
        call("r1", "read", json!({ "path": "a" }), Value::Null, 0, 1),
        call("r2", "read", json!({ "path": "b" }), Value::Null, 0, 1),
    ];
    let (facts, preview) = summarize(&members, "/project");
    assert_eq!(facts.duration(), "1s");
    assert_eq!(preview.edited.len(), 1);
    let file = &preview.edited[0];
    assert_eq!(file.name, "a.rs");
    // One line out and one in per edit.
    assert_eq!((file.added, file.removed), (2, 2), "{file:?}");
    assert_eq!(preview.others, ["2 reads"]);
}

#[test]
fn an_edited_file_on_windows_is_named_without_its_folders() {
    let edit = call(
        "e1",
        "edit",
        json!({ "path": r"C:\work\src\a.rs", "edits": [] }),
        Value::Null,
        0,
        1,
    );
    let (_, preview) = summarize(&[edit], r"C:\work");
    assert_eq!(preview.edited[0].name, "a.rs");
}

#[test]
fn the_chip_names_the_tool_and_the_end_of_its_argument() {
    let read = call(
        "c1",
        "read",
        json!({ "path": "/project/src/deep/file.rs" }),
        Value::Null,
        0,
        1,
    );
    assert_eq!(chip_label(&read, "/project"), "read · file.rs");
    let thought = Row {
        key: RowKey::Activity,
        version: 1,
        kind: RowKind::ThinkingGroup {
            parts: vec!["Hm".into()],
            streaming: false,
            redacted: false,
        },
    };
    assert_eq!(chip_label(&thought, "/project"), "Thought");
}
