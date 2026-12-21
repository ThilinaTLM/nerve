use super::*;

fn bash(status: AsyncBashStatus, started: &str, finished: Option<&str>) -> AsyncBash {
    serde_json::from_value(serde_json::json!({
        "id": "bash_1",
        "command": "make",
        "conversationId": "conv_1",
        "startedAt": started,
        "finishedAt": finished,
        "exitCode": null,
        "processRef": null,
        "status": status,
        "toolCallId": "tool_1",
        "workingDirectory": "/repo",
    }))
    .expect("async bash")
}

fn at(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .unwrap()
        .with_timezone(&Utc)
}

#[test]
fn duration_runs_to_now_until_the_command_finishes() {
    let mut b = bash(
        AsyncBashStatus::Completed,
        "2026-01-01T00:00:00Z",
        Some("2026-01-01T00:00:03Z"),
    );
    let now = at("2026-01-01T00:00:10Z");
    assert_eq!(duration_label(&b, now), "3s");
    b.status = AsyncBashStatus::Running;
    b.finished_at = None;
    assert_eq!(duration_label(&b, now), "10s");
}

#[test]
fn missing_or_invalid_timestamps_read_as_unknown_duration() {
    let now = at("2026-01-01T00:00:10Z");
    for status in [
        AsyncBashStatus::Completed,
        AsyncBashStatus::Failed,
        AsyncBashStatus::Cancelled,
        AsyncBashStatus::Lost,
        AsyncBashStatus::TimedOut,
    ] {
        let b = bash(status, "2026-01-01T00:00:00Z", None);
        assert_eq!(duration_label(&b, now), "Unknown duration");
    }
    let invalid = bash(AsyncBashStatus::Completed, "invalid", None);
    assert_eq!(duration_label(&invalid, now), "Unknown duration");
    let too_early = bash(
        AsyncBashStatus::Completed,
        "2026-01-01T00:00:00Z",
        Some("2025-01-01T00:00:00Z"),
    );
    assert_eq!(duration_label(&too_early, now), "Unknown duration");
    let running = bash(AsyncBashStatus::Running, "2026-01-01T00:00:00Z", None);
    assert_eq!(
        duration_label(&running, at("2025-01-01T00:00:00Z")),
        "Unknown duration"
    );
}

#[test]
fn exit_code_shows_as_the_web_readout() {
    let mut b = bash(AsyncBashStatus::Running, "2026-01-01T00:00:00Z", None);
    assert_eq!(exit_label(&b), None);
    b.exit_code = Some(7);
    assert_eq!(exit_label(&b).as_deref(), Some("exit 7"));
}
