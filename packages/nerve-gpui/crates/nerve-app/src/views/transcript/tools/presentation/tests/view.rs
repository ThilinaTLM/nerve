use serde_json::json;

use super::super::tests::{call, parse};
use super::*;

#[test]
fn read_label_counts_lines_or_names_the_range() {
    let plain = call(
        "read",
        json!({ "path": "a.txt" }),
        json!({ "content": "a\nb\n" }),
    );
    let ToolView::Read(view) = parse(&plain) else {
        panic!()
    };
    assert_eq!(view.line_label.as_deref(), Some("2 lines"));
    assert_eq!(view.path.as_deref(), Some("/workspace/a.txt"));
    assert_eq!(view.rel_path.as_deref(), Some("a.txt"));

    let ranged = call(
        "read",
        json!({ "path": "a.txt", "offset": 10, "limit": 5 }),
        json!({ "content": "a\nb\nc\n" }),
    );
    let ToolView::Read(view) = parse(&ranged) else {
        panic!()
    };
    assert_eq!(view.line_label.as_deref(), Some("lines 10–12"));
}

#[test]
fn hidden_lines_count_toward_totals_when_the_direction_matches() {
    let mut row = call(
        "bash",
        json!({ "command": "x" }),
        json!({ "content": "a\nb\n" }),
    );
    row.overflow = Some(crate::transcript::rows::PreviewOverflow {
        hidden: 98.,
        noun: "lines".into(),
        direction: Some("tail".into()),
    });
    let ToolView::Bash(view) = parse(&row) else {
        panic!()
    };
    assert_eq!(view.output_line_count, 100);
    // A head overflow does not describe a tail preview.
    row.overflow.as_mut().unwrap().direction = Some("head".into());
    let ToolView::Bash(view) = parse(&row) else {
        panic!()
    };
    assert_eq!(view.output_line_count, 2);
}

#[test]
fn background_bash_keeps_its_task() {
    let row = call(
        "bash",
        json!({ "command": "sleep 100" }),
        json!({ "content": "", "details": { "execution": {
            "disposition": "backgrounded", "taskId": "task_1", "status": "running",
            "elapsedMs": 5000, "terminalUpdate": "automatic" } } }),
    );
    let ToolView::Bash(view) = parse(&row) else {
        panic!()
    };
    assert_eq!(view.background.unwrap().task_id, "task_1");
}

#[test]
fn stored_images_read_by_asset_id() {
    let row = call(
        "read",
        json!({ "path": "p.png" }),
        json!({ "contentBlocks": [{ "type": "image", "assetId": "asset_1", "mimeType": "image/png" }] }),
    );
    let ToolView::Read(view) = parse(&row) else {
        panic!()
    };
    assert_eq!(view.image.unwrap().asset_id, "asset_1");
}

#[test]
fn grep_groups_matches_by_file_in_order() {
    let row = call(
        "grep",
        json!({ "pattern": "x", "path": "src" }),
        json!({ "path": "/workspace/src", "matches": [
            { "path": "a.rs", "line": 1, "text": "x" },
            { "path": "b.rs", "line": 2, "text": "x" },
            { "path": "a.rs", "line": 9, "text": "x" } ] }),
    );
    let ToolView::Grep(view) = parse(&row) else {
        panic!()
    };
    assert_eq!(view.groups.len(), 2);
    assert_eq!(view.groups[0].path, "a.rs");
    assert_eq!(view.groups[0].matches.len(), 2);
    assert_eq!(view.groups[0].open_path, "/workspace/src/a.rs");
}
