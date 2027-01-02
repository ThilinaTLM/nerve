use serde_json::json;

use super::system::{SubagentOutcome, parse_subagent_notice};
use super::*;

fn chip(text: &str) -> NoticeChip {
    NoticeChip::new(text)
}

// --- failures ----------------------------------------------------------------

#[test]
fn failures_are_categorised_and_reduced_to_their_public_message() {
    let rate = normalize_run_failure(r#"429 {"error":{"message":"Slow down","type":"x"}}"#, None);
    assert_eq!(rate.category, FailureCategory::RateLimit);
    assert_eq!(rate.message, "Slow down");
    assert_eq!(rate.http_status, Some(429));

    let auth = normalize_run_failure("Invalid API key provided", None);
    assert_eq!(auth.category, FailureCategory::Authentication);
    let connection = normalize_run_failure("fetch failed: socket hang up", None);
    assert_eq!(connection.category, FailureCategory::Connection);
    let provider = normalize_run_failure(r#"{"error":{"message":"Overloaded"}}"#, None);
    assert_eq!(
        (provider.category, provider.message.as_str()),
        (FailureCategory::Provider, "Overloaded")
    );
    assert_eq!(
        normalize_run_failure("503 upstream said no", None).http_status,
        Some(503)
    );
    assert_eq!(
        normalize_run_failure("boom", Some("harness")).category,
        FailureCategory::Harness
    );
    assert_eq!(
        normalize_run_failure("boom", None).category,
        FailureCategory::Unknown
    );
    assert_eq!(normalize_run_failure("  ", None).message, "Run failed.");
    assert_eq!(
        normalize_run_failure("Rate-limit reached", None).category,
        FailureCategory::RateLimit
    );
}

// --- run status ---------------------------------------------------------------

#[test]
fn a_retrying_run_surfaces_the_failure_and_describes_the_pending_retry() {
    let notice = run_status_notice(&RunNotice {
        error_message: Some("Connection lost".into()),
        failure_category: Some(FailureCategory::Connection),
        attempt: Some(2),
        max_retries: Some(5),
        http_status: Some(503),
        ..RunNotice::new(RunNoticeState::Retrying)
    });
    assert_eq!(notice.badge, "run_retrying");
    assert_eq!(notice.tone, NoticeTone::Destructive);
    assert_eq!(notice.glyph, NoticeGlyph::BellDot);
    assert!(!notice.busy);
    assert_eq!(notice.arg.as_deref(), Some("Connection error"));
    assert_eq!(
        notice.status_label,
        "Model request failed; waiting to retry"
    );
    assert_eq!(notice.error.as_deref(), Some("Connection lost"));
    assert_eq!(notice.summary, None);
    assert_eq!(
        notice.chips,
        vec![
            NoticeChip::toned("UI-only", NoticeTone::Neutral),
            chip("retry 2/5"),
            NoticeChip::mono("HTTP 503"),
        ]
    );
}

#[test]
fn a_run_status_without_text_keeps_its_error_treatment_without_inventing_any() {
    let notice = run_status_notice(&RunNotice::new(RunNoticeState::Retrying));
    assert_eq!(notice.tone, NoticeTone::Destructive);
    assert_eq!(notice.arg.as_deref(), Some("Run error"));
    assert_eq!(notice.error, None);
}

#[test]
fn failed_exhausted_and_interrupted_runs_name_themselves() {
    let label = |state| run_status_notice(&RunNotice::new(state));
    assert_eq!(label(RunNoticeState::Failed).badge, "run_failed");
    assert_eq!(
        label(RunNoticeState::RetryExhausted).status_label,
        "Run failed"
    );
    let interrupted = label(RunNoticeState::Interrupted);
    assert_eq!(
        (
            interrupted.badge.as_str(),
            interrupted.status_label.as_str()
        ),
        ("run_interrupted", "Run interrupted")
    );
}

#[test]
fn a_provider_status_in_the_text_becomes_the_chip() {
    let notice = run_status_notice(&RunNotice {
        error_message: Some(r#"429 {"error":{"message":"Too many requests"}}"#.into()),
        ..RunNotice::new(RunNoticeState::Failed)
    });
    assert_eq!(notice.arg.as_deref(), Some("Rate limit"));
    assert_eq!(notice.error.as_deref(), Some("Too many requests"));
    assert_eq!(notice.chips.last(), Some(&NoticeChip::mono("HTTP 429")));
}

// --- tasks ----------------------------------------------------------------------

fn task(event: &str, exit_code: Option<i64>) -> TaskNotice {
    TaskNotice {
        event: Some(event.into()),
        status: Some(event.into()),
        exit_code,
        ..TaskNotice::default()
    }
}

#[test]
fn a_background_exit_shows_its_code_with_its_status_tone() {
    for code in [0, 1, 127] {
        let notice = task_notice(&task("completed", Some(code)));
        let tone = if code == 0 {
            NoticeTone::Success
        } else {
            NoticeTone::Destructive
        };
        assert_eq!(notice.tone, tone);
        assert_eq!(
            notice.chips,
            vec![if code == 0 {
                chip("exit 0")
            } else {
                NoticeChip::toned(format!("exit {code}"), NoticeTone::Destructive)
            }]
        );
        assert_eq!(
            notice.badge,
            if code == 0 {
                "task_completed"
            } else {
                "task_exited"
            }
        );
    }
    // No invented exit code.
    assert_eq!(task_notice(&task("completed", None)).chips, vec![]);
    let signal = task_notice(&TaskNotice {
        signal: Some("SIGTERM".into()),
        status: Some("stopped".into()),
        ..task("cancelled", None)
    });
    assert_eq!(
        signal.chips,
        vec![NoticeChip::toned("signal SIGTERM", NoticeTone::Warning)]
    );
}

#[test]
fn a_launch_names_itself_and_shows_exit_and_command() {
    let failed = TaskNotice {
        launch: true,
        task_id: Some("launch_1".into()),
        task_name: Some("web".into()),
        command: Some("pnpm dev".into()),
        exit_code: Some(1),
        ..task("failed", None)
    };
    let notice = task_notice(&failed);
    assert_eq!(notice.badge, "launch_failed");
    assert_eq!(notice.tone, NoticeTone::Destructive);
    assert_eq!(notice.arg.as_deref(), Some("web"));
    assert_eq!(notice.status_label, "Launch failed: web");
    assert_eq!(
        notice.chips,
        vec![
            NoticeChip::toned("exit 1", NoticeTone::Destructive),
            NoticeChip::mono("pnpm dev"),
        ]
    );
    assert_eq!(
        notice.action.as_ref().map(|a| (&a.kind, a.label.as_str())),
        Some((
            &NoticeActionKind::OpenTask("launch_1".into()),
            "Open launch"
        ))
    );
    assert_eq!(
        launch_output_preview("[stdout]\nready\n[stderr]\nboom\nexit 1"),
        "ready\nboom\nexit 1"
    );
}

#[test]
fn a_status_chip_appears_only_when_the_name_does_not_say_it() {
    let notice = task_notice(&TaskNotice {
        status: Some("lost".into()),
        ..task("failed", None)
    });
    assert_eq!(
        notice.chips,
        vec![NoticeChip::toned("lost", NoticeTone::Neutral)]
    );
}

#[test]
fn a_task_shows_its_command_and_output() {
    let notice = task_notice(&TaskNotice {
        command: Some("a\nb".into()),
        output: Some("out\n".into()),
        ..task("completed", Some(0))
    });
    assert_eq!(notice.arg.as_deref(), Some("background task"));
    assert_eq!(notice.sections.len(), 2);
    assert_eq!(notice.sections[0].label, "Task command");
    assert_eq!(notice.sections[0].language, Some("bash"));
    assert!(notice.sections[1].tail && notice.sections[1].terminal);
    // Only launches have a details dialog.
    assert_eq!(notice.details, None);
    let inline = task_notice(&TaskNotice {
        command: Some("ls -la".into()),
        command_preview: Some("ls -la".into()),
        ..task("completed", Some(0))
    });
    assert_eq!(inline.arg.as_deref(), Some("ls -la"));
    assert!(inline.sections.is_empty());
}

// --- sub-agent and system events -------------------------------------------------

const REPORT: &str = "Sub-agent \"research\" (explore) completed.\nFindings\n[Showing the first 50.0KB of 61.2KB; 11.2KB omitted. Full response: /reports/research.md]";

#[test]
fn a_subagent_notice_separates_header_chips_and_response() {
    let notice = system_notice(REPORT, true);
    assert_eq!(notice.kind, NoticeKind::Subagent);
    assert_eq!(notice.arg.as_deref(), Some("research"));
    assert_eq!(notice.badge, "subagent_completed");
    assert_eq!(notice.tone, NoticeTone::Success);
    assert_eq!(notice.chips, vec![chip("explore")]);
    assert_eq!(notice.sections[0].text, "Findings");
    assert_eq!(
        notice.action.as_ref().map(|a| a.kind.clone()),
        Some(NoticeActionKind::OpenFile("/reports/research.md".into()))
    );
    let old = parse_subagent_notice(
        "Sub-agent \"a\" completed.\nbody\n[truncated; full response: /x/y.md]",
    )
    .expect("parses");
    assert_eq!(old.report_path.as_deref(), Some("/x/y.md"));
    assert_eq!(old.response, "body");
}

#[test]
fn a_failure_goes_to_the_error_surface_not_the_response() {
    let notice = system_notice(
        "Sub-agent \"research\" (explore) failed: connection lost\nPartial findings",
        true,
    );
    assert_eq!(notice.tone, NoticeTone::Destructive);
    assert_eq!(notice.error.as_deref(), Some("connection lost"));
    assert_eq!(notice.sections[0].text, "Partial findings");
}

#[test]
fn a_waiting_subagent_keeps_its_command_lines_and_provisional_response() {
    let text = "Sub-agent \"research\" (explore) is waiting on 1 background command and accepts follow-ups:\n\"pnpm test\" running 3m\nPartial findings";
    let parsed = parse_subagent_notice(text).expect("parses");
    assert_eq!(parsed.outcome, SubagentOutcome::Waiting);
    let notice = system_notice(text, true);
    assert_eq!(notice.badge, "subagent_waiting");
    assert_eq!(notice.tone, NoticeTone::Warning);
    assert_eq!(
        notice.sections[0].text,
        "\"pnpm test\" running 3m\nPartial findings"
    );
}

#[test]
fn unrecognised_text_is_kept_not_dropped() {
    let notice = system_notice("An unfamiliar update", true);
    assert_eq!(notice.badge, "subagent_update");
    assert_eq!(notice.arg.as_deref(), Some("sub-agent"));
    assert_eq!(notice.sections[0].text, "An unfamiliar update");
    let plain = system_notice("Heads up", false);
    assert_eq!(
        (plain.badge.as_str(), plain.kind),
        ("system_event", NoticeKind::System)
    );
}

#[test]
fn only_the_response_lines_count_for_the_preview_footer() {
    let lines: Vec<String> = (0..8).map(|i| format!("Finding {i}")).collect();
    let text = format!(
        "Sub-agent \"research\" (explore) completed.\n{}",
        lines.join("\n")
    );
    let notice = system_notice(&text, true);
    assert_eq!(notice.chips, vec![chip("explore"), chip("8 lines")]);
}

#[test]
fn a_fork_names_its_source_and_opens_it() {
    let notice = fork_notice(
        "conv_source",
        "Plan",
        "Forked from conversation conv_source.",
    );
    assert_eq!(notice.badge, "forked");
    assert_eq!(notice.glyph, NoticeGlyph::Branch);
    assert_eq!(notice.arg.as_deref(), Some("Plan"));
    assert_eq!(notice.status_label, "Forked from Plan; agent notified");
    assert_eq!(
        notice.action.map(|a| a.kind),
        Some(NoticeActionKind::OpenConversation("conv_source".into()))
    );
    assert_eq!(
        notice.sections[0].text,
        "Forked from conversation conv_source."
    );
}

// --- compaction ----------------------------------------------------------------------

#[test]
fn a_stored_checkpoint_reports_what_it_freed() {
    let details = json!({
        "reason": "threshold", "tokensAfter": 12_000, "compactedMessages": 40,
        "policy": { "contextWindow": 200_000, "thresholdTokens": 150_000 },
        "accounting": { "summaryTokens": 3000, "retainedTokens": 9000, "retainedMessages": 8,
                        "retentionBudgetExceeded": false },
    });
    let notice = compaction_event("# Summary\nline", 160_000, Some(&details));
    assert_eq!(notice.badge, "compacted");
    assert_eq!(notice.tone, NoticeTone::Success);
    assert_eq!(notice.arg.as_deref(), Some("auto compact"));
    assert_eq!(notice.status_label, "Context compacted");
    assert_eq!(
        notice.chips,
        vec![
            chip("160k before"),
            chip("≈12k after"),
            NoticeChip::toned("≈148k freed", NoticeTone::Success),
            chip("40 summarized"),
            chip("80% context"),
        ]
    );
    let details = notice.details.expect("details");
    assert!(
        details
            .description
            .expect("description")
            .contains("3.0k summary + 9.0k retained across 8 messages")
    );
    assert_eq!(details.text, "# Summary\nline");
}

#[test]
fn a_checkpoint_that_stays_above_the_threshold_warns() {
    let details = json!({ "tokensAfter": 160_000, "policy": { "thresholdTokens": 150_000 } });
    let notice = compaction_event("s", 170_000, Some(&details));
    assert_eq!(notice.tone, NoticeTone::Warning);
    assert!(
        notice
            .summary
            .expect("summary")
            .starts_with("Insufficient context reduction")
    );
    assert_eq!(notice.arg, None, "an unrecorded trigger is not manual");
}

#[test]
fn the_preview_of_a_checkpoint_is_its_last_lines() {
    let summary = (1..=10)
        .map(|n| format!("l{n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let notice = compaction_event(&summary, 1, None);
    assert_eq!(notice.sections[0].text, "l5\nl6\nl7\nl8\nl9\nl10");
    assert_eq!(notice.details.expect("details").text, summary);
}

fn operation(status: &str, preview: &str, error: Option<&str>) -> CompactionOperation {
    let mut value = json!({
        "attempt": 1, "headEventId": "evt_1", "id": "cmp_1", "reason": "overflow", "revision": 1,
        "startedAt": "2026-12-16T10:00:00.000Z", "status": status, "summaryPreview": preview,
    });
    if let Some(error) = error {
        value["errorMessage"] = json!(error);
    }
    serde_json::from_value(value).expect("valid operation")
}

use nerve_client::contracts::CompactionOperation;

#[test]
fn a_running_compaction_summarizes_then_streams_its_draft() {
    let start = compaction_operation(&operation("running", "", None), true).expect("shown");
    assert_eq!(start.badge, "compacting");
    assert!(start.busy);
    assert_eq!(start.arg.as_deref(), Some("overflow recovery"));
    assert_eq!(start.summary.as_deref(), Some("Summarizing recent work…"));
    let stopping = compaction_operation(&operation("stopping", "", None), true).expect("shown");
    assert_eq!(stopping.summary.as_deref(), Some("Stopping compaction…"));
    assert_eq!(stopping.status_label, "Stopping compaction");

    let draft = compaction_operation(&operation("running", "a\nb\n", None), true).expect("shown");
    assert_eq!(draft.summary, None);
    assert_eq!(draft.chips, vec![chip("3 lines")]);
    assert!(draft.sections[0].live && draft.sections[0].tail);
    assert_eq!(draft.sections[0].text, "a\nb");
}

#[test]
fn a_pending_compaction_can_be_cancelled_and_the_rest_end_clearly() {
    let queued = compaction_operation(&operation("queued", "", None), true).expect("shown");
    assert_eq!(
        queued.action.map(|a| a.kind),
        Some(NoticeActionKind::CancelCompaction)
    );
    assert_eq!(
        queued.summary.as_deref(),
        Some("Runs after the current step.")
    );
    assert_eq!(queued.badge, "compaction");
    assert_eq!(
        queued.chips,
        vec![NoticeChip::toned("scheduled", NoticeTone::Info)]
    );
    // Cancelled before it wrote anything, it leaves no card behind.
    assert_eq!(
        compaction_operation(&operation("cancelled", "", None), true),
        None
    );
    let failed = compaction_operation(&operation("failed", "", None), true).expect("shown");
    assert_eq!(
        failed.error.as_deref(),
        Some("Could not compact this conversation.")
    );
    assert_eq!(failed.tone, NoticeTone::Destructive);
    let cancelled =
        compaction_operation(&operation("cancelled", "half", None), true).expect("shown");
    assert_eq!(cancelled.badge, "compact_stopped");
    assert_eq!(
        cancelled.chips,
        vec![NoticeChip::toned("uncommitted draft", NoticeTone::Warning)]
    );
    assert!(!cancelled.sections[0].live);
    // A completed operation is its stored checkpoint; a failed one off its branch is gone.
    assert_eq!(
        compaction_operation(&operation("completed", "", None), true),
        None
    );
    assert_eq!(
        compaction_operation(&operation("failed", "", Some("x")), false),
        None
    );
}

// --- helpers --------------------------------------------------------------------------

#[test]
fn token_counts_read_like_the_web() {
    for (count, text) in [
        (950, "950"),
        (1_500, "1.5k"),
        (9_999, "10.0k"),
        (12_400, "12k"),
        (999_600, "1000k"),
        (1_200_000, "1.2M"),
        (45_000_000, "45M"),
    ] {
        assert_eq!(format_tokens(count), text, "{count}");
    }
    assert_eq!(plural(1, "line"), "1 line");
    assert_eq!(count_logical_lines("a\nb\n"), 2);
    assert_eq!(count_logical_lines(""), 0);
}

#[test]
fn a_check_in_on_one_command_names_it_and_opens_it() {
    let notice = check_in_notice(
        "Check whether this background work is still making progress:\n- Command bash_1 \"echo \"a\": b\": running 2m, no output yet",
    )
    .expect("parses");
    assert_eq!(notice.badge, "check_in");
    assert_eq!(notice.arg.as_deref(), Some("echo \"a\": b"));
    assert!(
        notice.sections[0]
            .text
            .ends_with("running 2m, no output yet")
    );
    assert_eq!(
        notice.action.map(|a| a.kind),
        Some(NoticeActionKind::OpenTask("bash_1".into()))
    );
}

#[test]
fn a_check_in_on_several_lists_them_and_other_text_is_left_to_the_plain_notice() {
    let notice = check_in_notice(
        "Check whether this background work is still making progress:\n- Command bash_1 \"make\": running 20m, last output 1s ago\n- Sub-agent \"Fixer\": running 30m, last step 4s ago",
    )
    .expect("parses");
    assert_eq!(notice.arg.as_deref(), Some("1 command, 1 sub-agent"));
    assert_eq!(notice.sections[0].text.lines().count(), 3);
    assert_eq!(check_in_notice("Look at this:\nsomething else"), None);
}
