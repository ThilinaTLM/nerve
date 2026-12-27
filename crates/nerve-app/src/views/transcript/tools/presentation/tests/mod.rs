//! Presentation of whole calls: the ported parser and presentation tests.

use serde_json::{Value, json};

mod real;

use super::activity::{Glyph, VisualStage};
use super::view::{ParseInput, ToolView, parse_tool_view};
use super::*;
use crate::transcript::rows::{LiveOutput, ToolKey, ToolRow, ToolStatus};

/// A settled call with these stored previews, in `/workspace`.
pub fn call(name: &str, args: Value, result: Value) -> ToolRow {
    ToolRow {
        key: ToolKey::Provider("call".into()),
        record_id: Some("tool_call".into()),
        name: name.into(),
        arguments: args.as_object().cloned().unwrap_or_default(),
        partial_args: None,
        status: ToolStatus::Completed,
        args_preview: args,
        result_preview: result,
        overflow: None,
        live_output: LiveOutput::default(),
        interaction: None,
        outcome_unknown: false,
        supervising: false,
        supervision: None,
        started_at: Some("2026-10-12T00:00:00.000Z".into()),
        finished_at: Some("2026-10-12T00:00:04.200Z".into()),
    }
}

pub fn parse(row: &ToolRow) -> ToolView {
    parse_tool_view(&ParseInput {
        row,
        cwd: "/workspace",
    })
}

pub fn ctx() -> PresentCtx<'static> {
    PresentCtx {
        cwd: "/workspace",
        queued_visible: true,
        extension: None,
    }
}

fn keys(chips: &[Chip]) -> Vec<String> {
    chips.iter().map(|c| c.key.clone()).collect()
}

#[test]
fn bash_exit_codes_prefer_the_top_level_result() {
    for name in ["bash", "async_bash"] {
        for (label, result, expected) in [
            (
                "top-level success wins",
                json!({ "exitCode": 0, "details": { "exitCode": 7 } }),
                Some(0),
            ),
            (
                "top-level failure wins",
                json!({ "exitCode": 7, "details": { "exitCode": 0 } }),
                Some(7),
            ),
            (
                "details success",
                json!({ "details": { "exitCode": 0 } }),
                Some(0),
            ),
            (
                "details failure",
                json!({ "details": { "exitCode": 7 } }),
                Some(7),
            ),
            (
                "null stays unknown",
                json!({ "details": { "exitCode": null } }),
                None,
            ),
            ("missing stays unknown", json!({ "details": {} }), None),
            (
                "string stays unknown",
                json!({ "details": { "exitCode": "0" } }),
                None,
            ),
        ] {
            let mut result = result;
            result["content"] = json!("output");
            let row = call(name, json!({ "command": "true" }), result);
            let ToolView::Bash(view) = parse(&row) else {
                panic!("{name}: not bash");
            };
            assert_eq!(view.exit_code, expected, "{name}: {label}");
        }
    }
}

#[test]
fn recorded_planning_tools_render_through_the_redacted_generic_fallback() {
    for name in ["plan_mode_enter", "plan_mode_force_exit"] {
        let row = call(
            name,
            json!({ "reason": "Historical planning request", "api_token": "private-token" }),
            json!({ "reason": "Historical outcome", "api_token": "private-result" }),
        );
        let ToolView::Generic(view) = parse(&row) else {
            panic!("{name}: not generic");
        };
        assert_eq!(view.tool_name, name);
        let text = format!("{view:?}");
        assert!(text.contains("Historical planning request"));
        assert!(text.contains("Historical outcome"));
        assert!(text.contains("[redacted]"));
        assert!(!text.contains("private-token") && !text.contains("private-result"));
    }
}

#[test]
fn edit_keeps_operation_failures_and_the_applied_count() {
    let row = call(
        "edit",
        json!({ "edits": [{ "oldText": "a", "newText": "b" }] }),
        json!({ "details": { "diff": "-a\n+b", "operationCount": 1, "appliedCount": 0,
                              "operations": [{ "index": 0, "type": "replace_text", "status": "failed", "error": "No match" }] } }),
    );
    let ToolView::Edit(view) = parse(&row) else {
        panic!()
    };
    assert_eq!(view.applied_count, Some(0));
    let ops = view.operations.unwrap();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].index, 0);
    assert_eq!(ops[0].status, view::OpStatus::Failed);
    assert_eq!(ops[0].error.as_deref(), Some("No match"));
}

#[test]
fn legacy_edit_diffs_have_no_operation_status() {
    let row = call(
        "edit",
        json!({ "edits": [{ "oldText": "a", "newText": "b" }] }),
        json!({ "details": { "diff": "-a\n+b" } }),
    );
    let ToolView::Edit(view) = parse(&row) else {
        panic!()
    };
    assert_eq!(view.operation_count, 1);
    assert_eq!(view.diff.as_deref(), Some("-a\n+b"));
    assert!(view.operations.is_none());
}

#[test]
fn write_prefers_structured_bytes_over_the_result_text() {
    let structured = call(
        "write",
        json!({}),
        json!({ "content": "Wrote 4 bytes", "details": { "bytes": 9, "outcome": "created" } }),
    );
    let ToolView::Write(view) = parse(&structured) else {
        panic!()
    };
    assert_eq!(view.bytes, Some(9.));
    assert_eq!(view.outcome.as_deref(), Some("created"));
    let legacy = call("write", json!({}), json!({ "content": "Wrote 4 bytes" }));
    let ToolView::Write(view) = parse(&legacy) else {
        panic!()
    };
    assert_eq!(view.bytes, Some(4.));
}

#[test]
fn grep_uses_authoritative_totals_not_the_bounded_matches() {
    let matches = json!([{ "path": "a", "line": 1, "text": "hit" }]);
    let structured = call(
        "grep",
        json!({}),
        json!({ "matches": matches, "details": { "totalMatches": 300, "totalFiles": 20 } }),
    );
    let ToolView::Grep(view) = parse(&structured) else {
        panic!()
    };
    assert_eq!((view.match_count, view.file_count), (300, 20));
    let legacy = call("grep", json!({}), json!({ "matches": matches }));
    let ToolView::Grep(view) = parse(&legacy) else {
        panic!()
    };
    assert_eq!(view.match_count, 1);
    assert_eq!(view.groups[0].matches[0].open_path, "/workspace/a");
}

#[test]
fn calls_of_removed_tools_render_generically() {
    for name in [
        "jira_search_issues",
        "confluence_get_page",
        "kroki_export",
        "generate_image",
    ] {
        let row = call(
            name,
            json!({ "jql": "project = APP" }),
            json!({ "content": "3 issues", "details": { "issues": [{ "key": "APP-1" }] } }),
        );
        assert!(matches!(parse(&row), ToolView::Generic(_)), "{name}");
    }
}

#[test]
fn quick_script_lists_artifacts_and_keeps_a_failed_outcome() {
    let row = call(
        "quick_script",
        json!({ "code": "return 1" }),
        json!({ "content": "1", "details": { "status": "completed", "durationMs": 12, "hostCalls": [],
            "artifacts": [{ "handle": "artifact:flow.png", "path": "/data/flow.png", "bytes": 2048,
                            "mediaType": "image/png", "width": 760, "height": 400 }] } }),
    );
    let ToolView::QuickScript(view) = parse(&row) else {
        panic!()
    };
    assert_eq!(view.artifacts[0].handle, "artifact:flow.png");
    assert_eq!(view.artifacts[0].width, Some(760));

    let failed = call(
        "quick_script",
        json!({ "code": "boom()" }),
        json!({ "content": "boom", "details": { "status": "failed", "error": "boom", "durationMs": 5, "hostCalls": [] } }),
    );
    let presentation = present(&failed, &ctx());
    assert_eq!(presentation.status.glyph, Glyph::Cross);
    assert_eq!(presentation.chips[0].text, "failed");
}

#[test]
fn extension_results_list_their_sections() {
    let row = call(
        "any_extension_tool",
        json!({ "query": "nerve" }),
        json!({ "content": "[]", "details": { "extension": "demo", "tool": "any_extension_tool",
            "sections": [{ "id": "results", "type": "links", "value": [{ "title": "T", "url": "https://x.test" }] }],
            "artifacts": [{ "handle": "artifact:a.png", "path": "/c/a.png", "bytes": 3, "mediaType": "image/png" }] } }),
    );
    let ToolView::Extension(view) = parse(&row) else {
        panic!()
    };
    assert_eq!(view.extension, "demo");
    assert_eq!(
        view.sections
            .iter()
            .map(|s| (s.id.as_str(), s.kind.as_str()))
            .collect::<Vec<_>>(),
        [("results", "links")]
    );
    assert_eq!(view.artifacts[0].handle, "artifact:a.png");
    let plain = call(
        "any_extension_tool",
        json!({}),
        json!({ "content": "plain" }),
    );
    assert!(matches!(parse(&plain), ToolView::Generic(_)));
}

#[test]
fn bash_exit_chip_is_coloured_only_on_failure() {
    for code in [0, 1, 127, -1] {
        let row = call(
            "bash",
            json!({ "command": "true" }),
            json!({ "content": "", "exitCode": code }),
        );
        let presentation = present(&row, &ctx());
        let exit = presentation.chips.iter().find(|c| c.key == "exit").unwrap();
        assert_eq!(exit.text, format!("exit {code}"));
        assert_eq!(
            exit.tone,
            if code == 0 {
                Tone::Neutral
            } else {
                Tone::Destructive
            }
        );
    }
    for status in [ToolStatus::Completed, ToolStatus::Running] {
        let mut row = call("bash", json!({ "command": "true" }), Value::Null);
        row.status = status;
        assert!(present(&row, &ctx()).chips.iter().all(|c| c.key != "exit"));
    }
}

#[test]
fn argument_chips_keep_their_order_through_completion() {
    let cases = [
        (
            "bash",
            json!({ "command": "true", "timeout": 30 }),
            json!({ "exitCode": 0 }),
        ),
        (
            "edit",
            json!({ "path": "a", "edits": [{ "oldText": "old", "newText": "new" }] }),
            json!({ "details": { "diff": "-old\n+new", "operationCount": 1, "operations": [] } }),
        ),
    ];
    for (name, args, result) in cases {
        let completed = call(name, args.clone(), result);
        let mut executing = call(name, args.clone(), Value::Null);
        executing.status = ToolStatus::Running;
        let mut drafting = call(name, Value::Null, Value::Null);
        drafting.status = ToolStatus::Drafting;
        drafting.partial_args = Some(args.to_string());
        drafting.arguments = args.as_object().cloned().unwrap();
        let stages = [drafting, executing, completed].map(|row| keys(&present(&row, &ctx()).chips));
        assert!(!stages[0].is_empty(), "{name}");
        for current in &stages {
            assert_eq!(&current[..stages[0].len()], &stages[0][..], "{name}");
        }
        assert!(stages.iter().flatten().all(|k| !k.is_empty()));
    }
}

#[test]
fn bash_card_shows_command_section_and_output_tail() {
    let mut row = call(
        "bash",
        json!({ "command": "cargo build\ncargo test" }),
        json!({ "content": "ok\n" , "exitCode": 0 }),
    );
    let done = present(&row, &ctx());
    assert_eq!(done.primary.as_ref().unwrap().text, "inline");
    assert!(matches!(
        &done.body[0],
        Section::Code {
            label: Some("Command"),
            language: Some("bash"),
            ..
        }
    ));
    assert!(matches!(
        &done.body[1],
        Section::Output {
            label: Some("Output"),
            live: false,
            ..
        }
    ));
    assert_eq!(done.status.glyph, Glyph::Check);
    assert_eq!(done.lead.chip(0).text, "4.2s");

    // Running with live output: a spinner, a live tail and a clock.
    row.status = ToolStatus::Running;
    row.result_preview = Value::Null;
    row.finished_at = None;
    row.live_output.push(Some("stdout"), "building\n");
    let running = present(&row, &ctx());
    assert_eq!(running.status.glyph, Glyph::Spinner);
    assert!(matches!(
        running.body.last(),
        Some(Section::Output { live: true, .. })
    ));
    assert!(running.ticking());
    assert_eq!(running.stage, VisualStage::Executing);
}

#[test]
fn failed_call_carries_its_error_and_hides_the_result() {
    let mut row = call(
        "bash",
        json!({ "command": "false" }),
        json!({ "content": "boom: exit 1" }),
    );
    row.status = ToolStatus::Failed;
    let presentation = present(&row, &ctx());
    assert_eq!(presentation.error.as_deref(), Some("boom: exit 1"));
    assert_eq!(presentation.status.glyph, Glyph::Cross);
    assert!(presentation.sections.error_visible);
    assert_eq!(presentation.sections.result_mode, ResultMode::None);

    row.status = ToolStatus::Denied;
    let denied = present(&row, &ctx());
    assert_eq!(denied.lead.chip(0).text, "denied");
    assert!(denied.error.is_none());

    row.status = ToolStatus::Cancelled;
    let cancelled = present(&row, &ctx());
    assert_eq!(cancelled.status.glyph, Glyph::CrossMuted);
}

#[test]
fn drafting_write_streams_its_content_tail() {
    let content = (0..30)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\\n");
    let mut row = call("write", Value::Null, Value::Null);
    row.status = ToolStatus::Drafting;
    row.finished_at = None;
    row.started_at = None;
    row.record_id = None;
    row.partial_args = Some(format!(
        "{{\"path\":\"/workspace/src/a.rs\",\"content\":\"{content}"
    ));
    let presentation = present(&row, &ctx());
    assert_eq!(presentation.primary.as_ref().unwrap().text, "src/a.rs");
    assert_eq!(presentation.status.glyph, Glyph::Spinner);
    let Section::Code {
        text, tail: true, ..
    } = &presentation.body[0]
    else {
        panic!("{:?}", presentation.body);
    };
    // Drafts keep a window of the last 10 lines (6 + overscan 4).
    assert_eq!(text.lines().count(), 10);
    assert!(text.ends_with("line 29"));
    assert!(presentation.chips.iter().any(|c| c.text == "30 lines"));
    assert_eq!(presentation.lead.chip(0).text, "drafting");
    assert!(!presentation.can_view_details);
}

#[test]
fn code_arguments_highlight_once_complete() {
    let language = |row: &ToolRow| match &present(row, &ctx()).body[0] {
        Section::Code { language, .. } => *language,
        other => panic!("{other:?}"),
    };
    let mut row = call(
        "python_exec",
        json!({ "code": "a = 1\nb = 2" }),
        Value::Null,
    );
    row.finished_at = None;
    // Complete, before the call has run.
    row.status = ToolStatus::Pending;
    assert_eq!(language(&row), Some("python"));

    row.status = ToolStatus::Drafting;
    row.partial_args = Some("{\"code\":\"a = 1\\nb = ".into());
    assert_eq!(language(&row), None);
}

#[test]
fn read_highlights_by_extension_and_empty_files_say_so() {
    let row = call(
        "read",
        json!({ "path": "/workspace/src/main.rs", "offset": 10, "limit": 3 }),
        json!({ "content": "a\nb\nc\n" }),
    );
    let presentation = present(&row, &ctx());
    assert_eq!(presentation.primary.as_ref().unwrap().text, "src/main.rs");
    assert!(matches!(
        &presentation.body[0],
        Section::Code {
            language: Some("rust"),
            ..
        }
    ));
    // The range chip comes from the arguments; the result adds none.
    assert_eq!(
        presentation
            .chips
            .iter()
            .filter(|c| c.key == "read-range")
            .count(),
        1
    );
    assert_eq!(presentation.chips[0].text, "lines 10–12");

    let empty = call(
        "read",
        json!({ "path": "/workspace/a.txt" }),
        json!({ "content": "" }),
    );
    assert!(matches!(
        present(&empty, &ctx()).body[0],
        Section::Empty("Empty file.")
    ));
}

#[test]
fn settled_edit_shows_diffs_with_counts() {
    let row = call(
        "edit",
        json!({ "path": "/workspace/a.ts", "edits": [
            { "oldText": "a", "newText": "b\nc" }, { "oldText": "x", "newText": "y" } ] }),
        json!({ "details": { "diff": "--- a\n+++ a\n-a\n+b\n+c", "operationCount": 2, "operations": [] } }),
    );
    let presentation = present(&row, &ctx());
    let texts: Vec<&str> = presentation.chips.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["+3", "−2"]);
    let Section::Diffs { sections, .. } = &presentation.body[0] else {
        panic!("{:?}", presentation.body)
    };
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0].caption.as_deref(), Some("Edit 1"));
    assert_eq!(sections[0].text.as_deref(), Some("-a\n+b\n+c"));
}

#[test]
fn unknown_tools_show_key_values_and_recorded_arguments_on_failure() {
    let mut row = call(
        "mystery_tool",
        json!({ "target": "alpha", "token": "hidden" }),
        json!({ "answer": 42 }),
    );
    let presentation = present(&row, &ctx());
    assert_eq!(presentation.primary.as_ref().unwrap().text, "alpha");
    assert!(presentation.chips.iter().any(|c| c.text == "recorded tool"));
    let Section::KeyValues { items, .. } = &presentation.body[0] else {
        panic!("{:?}", presentation.body)
    };
    assert_eq!(items[0].value, "42");

    row.status = ToolStatus::Failed;
    row.result_preview = json!("it broke");
    let failed = present(&row, &ctx());
    assert_eq!(failed.error.as_deref(), Some("it broke"));
}

#[test]
fn queued_calls_read_as_running_until_the_delay_passes() {
    let mut row = call("bash", json!({ "command": "ls" }), Value::Null);
    row.status = ToolStatus::Pending;
    let early = present(
        &row,
        &PresentCtx {
            queued_visible: false,
            ..ctx()
        },
    );
    assert_eq!(early.stage, VisualStage::Executing);
    let late = present(&row, &ctx());
    assert_eq!(late.stage, VisualStage::Queued);
    assert_eq!(late.status.glyph, Glyph::Queued);
    assert_eq!(late.lead.chip(0).text, "queued");
}
