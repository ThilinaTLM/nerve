use super::*;
use crate::transcript::rows::{RowKind, ToolStatus};

#[test]
fn every_tool_appears_in_every_state() {
    let mut transcript = Transcript::new(Vec::new(), None);
    let head = append(&mut transcript, 1, None);
    assert!(head.is_some());
    let tools = samples().len();
    let mut seen: Vec<(String, ToolStatus)> = Vec::new();
    for row in transcript.rows() {
        if let RowKind::Tool(tool) = &row.kind {
            seen.push((tool.name.clone(), tool.status));
        }
    }
    assert_eq!(seen.len(), tools * State::ALL.len());
    for status in [
        ToolStatus::Completed,
        ToolStatus::Failed,
        ToolStatus::Denied,
        ToolStatus::Cancelled,
        ToolStatus::Running,
        ToolStatus::Drafting,
    ] {
        assert_eq!(
            seen.iter().filter(|(_, s)| *s == status).count(),
            tools,
            "{status:?}"
        );
    }
}

#[test]
fn running_bash_has_live_output_and_drafts_keep_partial_arguments() {
    let mut transcript = Transcript::new(Vec::new(), None);
    append(&mut transcript, 1, None);
    let tool = |status, name: &str| {
        transcript.rows().iter().find_map(|row| match &row.kind {
            RowKind::Tool(t) if t.status == status && t.name == name => Some((**t).clone()),
            _ => None,
        })
    };
    let running = tool(ToolStatus::Running, "bash").unwrap();
    assert!(running.live_output.combined().text().contains("crate-13"));
    let drafting = tool(ToolStatus::Drafting, "write").unwrap();
    assert!(drafting.partial_args.unwrap().starts_with("{\""));
}

#[test]
fn rows_carry_what_the_card_needs_from_real_events() {
    let mut transcript = Transcript::new(Vec::new(), None);
    append(&mut transcript, 1, None);
    let find = |status, name: &str| {
        transcript
            .rows()
            .iter()
            .find_map(|row| match &row.kind {
                RowKind::Tool(t) if t.status == status && t.name == name => Some((**t).clone()),
                _ => None,
            })
            .unwrap()
    };
    // An open running call started when its state last changed.
    let running = find(ToolStatus::Running, "bash");
    assert_eq!(
        running.started_at.as_deref(),
        Some("2026-12-17T10:00:01.000Z")
    );
    assert!(running.record_id.is_some() && running.finished_at.is_none());
    // A settled call has both ends of its run and its stored previews.
    let done = find(ToolStatus::Completed, "bash");
    assert!(done.started_at.is_some() && done.finished_at.is_some());
    assert!(done.result_preview.get("content").is_some());
    assert!(done.live_output.is_empty());
}
