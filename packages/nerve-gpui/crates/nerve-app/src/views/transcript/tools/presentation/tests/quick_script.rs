//! Ported from `quick-script-calls.test.ts` and the quick_script cases of
//! `tool-result-parser.test.ts`, plus the card body's derivations.

use serde_json::json;

use super::*;
use crate::transcript::rows::{PlannedOperation, ToolStatus};
use crate::views::transcript::tools::presentation::tests::{call, parse};
use crate::views::transcript::tools::presentation::view::ToolView;

fn edit(files: u64, dry_run: bool) -> CallEdit {
    CallEdit {
        files,
        added: 5,
        removed: 3,
        dry_run,
        diff: String::new(),
        diff_file: None,
    }
}

#[test]
fn edit_statistic_counts_files_and_lines() {
    assert_eq!(
        edit_stat_parts(&edit(2, false)),
        EditStat {
            files: "2 files".into(),
            added: "+5".into(),
            removed: "−3".into(),
            dry_run: false,
        }
    );
    assert_eq!(edit_stat_parts(&edit(1, false)).files, "1 file");
    assert_eq!(
        edit_stat_label(&edit(2, false)),
        "2 files changed, 5 added, 3 removed"
    );
}

#[test]
fn edit_statistic_marks_a_dry_run() {
    assert!(edit_stat_parts(&edit(2, true)).dry_run);
    assert!(edit_stat_label(&edit(2, true)).ends_with(", dry run"));
}

fn file(path: &str, diff: &str) -> FileDiff {
    FileDiff {
        path: path.into(),
        diff: diff.into(),
    }
}

#[test]
fn split_edit_diff_splits_per_file_without_headers() {
    let diff = [
        "--- src/a.ts",
        "+++ src/a.ts",
        "@@ -1,2 +1,2 @@",
        " keep",
        "-old",
        "+new",
        "--- src/b.ts",
        "+++ src/b.ts",
        "@@ -3 +3 @@",
        "-x",
        "+y",
    ]
    .join("\n");
    assert_eq!(
        split_edit_diff(&diff),
        (
            vec![
                file("src/a.ts", "@@ -1,2 +1,2 @@\n keep\n-old\n+new"),
                file("src/b.ts", "@@ -3 +3 @@\n-x\n+y"),
            ],
            false
        )
    );
}

#[test]
fn split_edit_diff_keeps_header_lookalikes_in_their_hunk() {
    let diff = [
        "--- notes.md",
        "+++ notes.md",
        "@@ -1,1 +1,1 @@",
        "--- old rule",
        "+++ new rule",
    ]
    .join("\n");
    let (files, _) = split_edit_diff(&diff);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].diff, "@@ -1,1 +1,1 @@\n--- old rule\n+++ new rule");
}

#[test]
fn split_edit_diff_drops_the_truncation_note() {
    let (files, cut) = split_edit_diff(
        "--- a\n+++ a\n@@ -1,40 +1,40 @@\n-one\n+uno\n[diff truncated; full diff: artifact:edit-1.diff]",
    );
    assert!(cut);
    assert_eq!(files[0].diff, "@@ -1,40 +1,40 @@\n-one\n+uno");
    assert!(split_edit_diff("--- a\n+++ a\n@@ -1 +1 @@\n-a\n[diff truncated]").1);
}

#[test]
fn split_edit_diff_keeps_a_headerless_diff_as_one_unnamed_file() {
    assert_eq!(
        split_edit_diff("@@ -1 +1 @@\n-a\n+b").0,
        vec![file("", "@@ -1 +1 @@\n-a\n+b")]
    );
    assert!(split_edit_diff("").0.is_empty());
}

#[test]
fn recognises_the_no_output_placeholder() {
    assert!(is_no_output_text("ok, no output"));
    assert!(is_no_output_text(
        "ok, no output (the last expression was undefined or empty)"
    ));
    assert!(!is_no_output_text("ok, no output\nUpdated: file a.ts"));
    assert!(!is_no_output_text("ok"));
}

#[test]
fn live_calls_list_in_call_order_while_the_script_runs() {
    let lines = [
        // A tail-cut first line is skipped.
        r#"ed","seq":9}"#.to_string(),
        json!({ "phase": "started", "seq": 1, "method": "jira.issues.get", "summary": "A-2" })
            .to_string(),
        json!({ "phase": "started", "seq": 0, "method": "jira.issues.get", "summary": "A-1" })
            .to_string(),
        json!({ "phase": "finished", "seq": 0, "method": "jira.issues.get", "summary": "A-1",
                "outcome": "completed", "durationMs": 40 })
        .to_string(),
    ];
    let mut row = call(
        "quick_script",
        json!({ "code": "x" }),
        serde_json::Value::Null,
    );
    row.status = ToolStatus::Running;
    row.result_preview = serde_json::Value::Null;
    row.live_output
        .push(Some(CALLS_STREAM), &format!("{}\n", lines.join("\n")));
    let ToolView::QuickScript(view) = parse(&row) else {
        panic!("wrong kind")
    };
    assert_eq!(
        view.host_calls
            .iter()
            .map(|c| (c.summary.as_deref().unwrap(), c.outcome.as_str()))
            .collect::<Vec<_>>(),
        [("A-1", "completed"), ("A-2", "running")]
    );
    assert!(view.live_calls);
    assert_eq!(view.output, "", "the stream is calls, not output");
}

#[test]
fn stored_calls_carry_duration_targets_and_edits() {
    let row = call(
        "quick_script",
        json!({ "code": "files.edit()" }),
        json!({ "content": "ok", "details": { "status": "completed", "durationMs": 9, "hostCalls": [
            { "method": "files.edit", "summary": "src/*.ts", "outcome": "completed", "durationMs": 41,
              "targets": ["file:src/a.ts"],
              "edit": { "files": 2, "added": 3, "removed": 2, "diff": "@@ -1 +1 @@\n-a\n+b", "dryRun": true } } ] } }),
    );
    let ToolView::QuickScript(view) = parse(&row) else {
        panic!("wrong kind")
    };
    let call = &view.host_calls[0];
    assert_eq!(call.duration_ms, Some(41.));
    assert_eq!(call.targets, ["file:src/a.ts"]);
    let edit = call.edit.as_ref().unwrap();
    assert_eq!(
        (edit.files, edit.added, edit.removed, edit.dry_run),
        (2, 3, 2, true)
    );
    assert!(!view.live_calls);
}

fn artifact(handle: &str) -> Artifact {
    Artifact {
        handle: handle.into(),
        path: format!("/a/{handle}"),
        bytes: 1,
        media_type: "image/png".into(),
        width: None,
        height: None,
    }
}

#[test]
fn summary_parts_link_exact_artifact_handles() {
    let artifacts = [artifact("artifact:a1"), artifact("artifact:chart.png")];
    assert_eq!(
        summary_parts("wrote artifact:chart.png and artifact:a10.", &artifacts),
        [
            SummaryPart::Text("wrote ".into()),
            SummaryPart::Artifact(1),
            SummaryPart::Text(" and artifact:a10.".into()),
        ]
    );
    assert_eq!(
        summary_parts("artifact:a1", &artifacts),
        [SummaryPart::Artifact(0)]
    );
}

fn host_call(n: usize) -> HostCall {
    HostCall {
        method: "jira.issues.get".into(),
        summary: Some(format!("A-{n}")),
        outcome: "completed".into(),
        error: None,
        duration_ms: Some(10.),
        targets: Vec::new(),
        edit: None,
    }
}

fn script(calls: usize) -> QuickScriptView {
    QuickScriptView {
        code: Some("x".into()),
        output: String::new(),
        status: Some("completed".into()),
        error: None,
        duration_ms: Some(5.),
        output_truncated: false,
        host_calls: (0..calls).map(host_call).collect(),
        live_calls: false,
        planned_operations: Vec::new(),
        artifacts: Vec::new(),
        created: Vec::new(),
    }
}

#[test]
fn settled_calls_show_the_first_six_then_a_count() {
    let body = script_body(&script(9), ToolStatus::Completed, false).unwrap();
    assert_eq!(body.calls.len(), 6);
    assert_eq!((body.first_shown, body.more), (0, 3));
    assert_eq!(body.calls[0].summary.as_deref(), Some("A-0"));
    let all = script_body(&script(9), ToolStatus::Completed, true).unwrap();
    assert_eq!((all.calls.len(), all.more), (9, 0));
}

#[test]
fn live_calls_keep_the_newest_in_view() {
    let mut view = script(9);
    view.live_calls = true;
    view.status = None;
    let body = script_body(&view, ToolStatus::Running, false).unwrap();
    assert_eq!((body.first_shown, body.more), (3, 0));
    assert_eq!(body.calls[0].summary.as_deref(), Some("A-3"));
    assert_eq!(body.end, ScriptEnd::Nothing);
}

#[test]
fn planned_operations_show_until_calls_exist() {
    let mut view = script(0);
    view.status = None;
    view.planned_operations = vec![PlannedOperation {
        operation: "jira.issues.get".into(),
        targets: vec!["jira:issue/A-1".into()],
        targets_known: true,
        count: 1,
    }];
    let body = script_body(&view, ToolStatus::Pending, false).unwrap();
    assert_eq!(body.planned, ["jira.issues.get · jira:issue/A-1"]);
    view.host_calls = vec![host_call(0)];
    assert!(
        script_body(&view, ToolStatus::Running, false)
            .unwrap()
            .planned
            .is_empty()
    );
}

#[test]
fn the_end_is_output_then_failure_then_no_output() {
    let mut view = script(0);
    view.output = "ok, no output".into();
    assert_eq!(
        script_body(&view, ToolStatus::Completed, false)
            .unwrap()
            .end,
        ScriptEnd::NoOutput
    );
    view.status = Some("timed_out".into());
    assert_eq!(
        script_body(&view, ToolStatus::Completed, false)
            .unwrap()
            .end,
        ScriptEnd::Failure("timed out".into())
    );
    view.error = Some("boom".into());
    assert_eq!(
        script_body(&view, ToolStatus::Completed, false)
            .unwrap()
            .end,
        ScriptEnd::Failure("boom".into())
    );
    view.output = "printed".into();
    assert_eq!(
        script_body(&view, ToolStatus::Completed, false)
            .unwrap()
            .end,
        ScriptEnd::Output("printed".into())
    );
    let mut running = script(0);
    running.status = None;
    assert_eq!(script_body(&running, ToolStatus::Running, false), None);
}

#[test]
fn artifacts_named_in_a_summary_are_not_listed_again() {
    let mut view = script(1);
    view.host_calls[0].summary = Some("saved artifact:b.png".into());
    view.artifacts = vec![artifact("artifact:a.png"), artifact("artifact:b.png")];
    let body = script_body(&view, ToolStatus::Completed, false).unwrap();
    assert_eq!(body.unnamed_artifacts, [0]);
}
