use super::*;

fn project() -> Project {
    serde_json::from_value(json!({
        "id": "proj_1",
        "name": "Nerve",
        "directory": "/work/nerve",
        "createdAt": "2026-01-01T00:00:00Z",
        "updatedAt": "2026-01-01T00:00:00Z"
    }))
    .expect("project")
}

#[test]
fn session_fields_match_the_web_and_fill_missing_values_with_dashes() {
    let project = project();
    let status = ("daemon_123", "/home/me/.nerve/");
    let fields = session_fields(Some(&project), Some("conv_1"), Some(status));
    assert_eq!(
        session_fields_text(&fields),
        "Project: Nerve\nDirectory: /work/nerve\nConversation: conv_1\nDaemon: daemon_123\nData: /home/me/.nerve/conversations/conv_1"
    );
    let draft = session_fields(Some(&project), None, Some(status));
    assert_eq!(
        session_fields_text(&draft),
        "Project: Nerve\nDirectory: /work/nerve\nConversation: —\nDaemon: daemon_123\nData: —"
    );
    assert_eq!(
        session_fields_text(&session_fields(None, None, None)),
        "Project: —\nDirectory: —\nConversation: —\nDaemon: —\nData: —"
    );
}

#[test]
fn conversation_data_path_trims_trailing_separators() {
    assert_eq!(
        conversation_data_path("/data/", "conv_1"),
        "/data/conversations/conv_1"
    );
    assert_eq!(
        conversation_data_path("C:\\data\\", "conv_1"),
        "C:\\data\\conversations\\conv_1"
    );
}

#[test]
fn token_counts_follow_the_web_format() {
    assert_eq!(format_tokens(818), "818");
    assert_eq!(format_tokens(4_500), "4.5k");
    assert_eq!(format_tokens(39_000), "39k");
    assert_eq!(format_tokens(1_000_000), "1.0M");
    assert_eq!(format_tokens(12_345_678), "12M");
    assert_eq!(format_tokens(2_500_000_000), "2.5B");
    assert_eq!(format_tokens(12_000_000_000), "12B");
    assert_eq!(format_tokens(2_500_000_000_000), "2.5T");
    assert_eq!(format_tokens(12_000_000_000_000), "12T");
}

#[test]
fn the_compact_button_schedules_during_a_run_and_cancels_until_it_starts() {
    use CompactionOperationStatus as Status;
    for (compaction, busy, expected) in [
        (None, false, CompactButton::Now),
        (Some(Status::Completed), false, CompactButton::Now),
        (None, true, CompactButton::Schedule),
        (Some(Status::Failed), true, CompactButton::Schedule),
        (Some(Status::Queued), true, CompactButton::CancelScheduled),
        (Some(Status::Running), true, CompactButton::Compacting),
        (Some(Status::Stopping), true, CompactButton::Compacting),
    ] {
        assert_eq!(CompactButton::of(compaction, busy, false, None), expected);
    }
    assert_eq!(
        CompactButton::of(None, true, true, None),
        CompactButton::ScheduleAfterPrompts
    );
    // Only an idle conversation with nothing to summarize has no use for it.
    let idle = |compactable| CompactButton::of(None, false, false, compactable);
    assert_eq!(idle(Some(false)), CompactButton::Nothing);
    assert_eq!(idle(Some(true)), CompactButton::Now);
    assert_eq!(
        CompactButton::of(None, true, false, Some(false)),
        CompactButton::Schedule
    );
}
