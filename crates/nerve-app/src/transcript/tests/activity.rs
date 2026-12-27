use super::*;

const NOW: i64 = 1_767_226_200_000; // 2026-01-01T00:10:00Z

fn input() -> ActivityInput {
    ActivityInput {
        sending: false,
        active_run: None,
        last_outcome: None,
        stopping: false,
        compaction: None,
        tail: TailPhase::Thinking,
        now_ms: NOW,
        run_seen_ms: NOW,
        last_change_ms: NOW,
        outcome_seen_ms: None,
        pending: Vec::new(),
        waiting_seen_ms: None,
        stopped_seen_ms: None,
    }
}

fn pending() -> Vec<PendingWork> {
    vec![
        PendingWork {
            kind: PendingKind::Agent,
            id: "c1".into(),
            label: "auth-research".into(),
            title: "auth-research".into(),
            model: None,
            since_ms: None,
        },
        PendingWork {
            kind: PendingKind::Command,
            id: "b1".into(),
            label: "pnpm test".into(),
            title: "pnpm test".into(),
            model: None,
            since_ms: None,
        },
    ]
}

fn run(started_ago_ms: i64) -> ActiveRun {
    ActiveRun {
        status: ActiveRunStatus::Running,
        started_ms: Some(NOW - started_ago_ms),
        turns: 0,
        retry: None,
    }
}

fn outcome(kind: RunOutcomeKind) -> RunOutcome {
    RunOutcome {
        run_id: "r1".into(),
        outcome: kind,
        started_ms: Some(NOW - 60_000),
        ended_ms: Some(NOW - 60_000 + 42_000),
    }
}

#[test]
fn stop_while_waiting_shows_stopping_then_the_stopped_cue() {
    let stopping = derive_run_activity(&ActivityInput {
        pending: pending(),
        stopping: true,
        ..input()
    });
    assert_eq!(stopping.label.as_deref(), Some("Stopping…"));
    let cue = |ago| {
        derive_run_activity(&ActivityInput {
            stopped_seen_ms: Some(NOW - ago),
            ..input()
        })
    };
    let drained = cue(0);
    assert_eq!(
        (drained.kind, drained.open),
        (RunActivityKind::Stopped, true)
    );
    let exiting = cue(2_300);
    assert_eq!((exiting.open, exiting.mounted), (false, true));
    assert!(!cue(10_000).mounted);
}

#[test]
fn pending_work_keeps_a_slow_waiting_row() {
    let view = derive_run_activity(&ActivityInput {
        pending: pending(),
        waiting_seen_ms: Some(NOW - 4 * 60_000),
        ..input()
    });
    assert_eq!(
        (view.mounted, view.open, view.kind),
        (true, true, RunActivityKind::Waiting)
    );
    assert_eq!(view.label.as_deref(), Some("Waiting for"));
    assert_eq!(view.spinner_rate, WAITING_SPINNER_RATE);
    assert_eq!(view.pending, pending());
    assert_eq!(view.elapsed_label(NOW).as_deref(), Some("4:00"));
    // The wait counts from the end of the last run.
    let after_run = derive_run_activity(&ActivityInput {
        pending: pending(),
        waiting_seen_ms: Some(NOW),
        last_outcome: Some(RunOutcome {
            ended_ms: Some(NOW - 2 * 60_000),
            ..outcome(RunOutcomeKind::Completed)
        }),
        ..input()
    });
    assert_eq!(after_run.elapsed_label(NOW).as_deref(), Some("2:00"));
    // A turn starting returns to the running state; nothing pending shows nothing.
    let running = derive_run_activity(&ActivityInput {
        pending: pending(),
        sending: true,
        ..input()
    });
    assert_ne!(running.kind, RunActivityKind::Waiting);
    assert!(running.pending.is_empty());
    assert!(!derive_run_activity(&input()).mounted);
}

#[test]
fn retry_is_offered_only_after_a_long_wait() {
    let at = |waited| {
        derive_run_activity(&ActivityInput {
            sending: true,
            active_run: Some(run(60_000)),
            last_change_ms: NOW - waited,
            ..input()
        })
    };
    let long = at(LONG_WAIT_MS);
    assert_eq!(long.label.as_deref(), Some("Still thinking…"));
    assert!(long.retry_eligible);
    assert_eq!(long.spinner_rate, 0.5);
    assert!(!at(5_000).retry_eligible);
    // The elapsed timer follows the run, not the wait.
    assert_eq!(at(0).elapsed_label(NOW).as_deref(), Some("1:00"));
}

#[test]
fn compaction_owns_the_row() {
    let manual = derive_run_activity(&ActivityInput {
        compaction: Some(CompactionActivity::Running),
        run_seen_ms: NOW - 60_000,
        ..input()
    });
    assert_eq!(manual.label.as_deref(), Some("Compacting context…"));
    assert_eq!(manual.elapsed_label(NOW), None);
    let automatic = derive_run_activity(&ActivityInput {
        sending: true,
        compaction: Some(CompactionActivity::Running),
        active_run: Some(run(3 * 60_000)),
        ..input()
    });
    assert_eq!(automatic.elapsed_label(NOW).as_deref(), Some("3:00"));
    let stopping = derive_run_activity(&ActivityInput {
        compaction: Some(CompactionActivity::Stopping),
        ..input()
    });
    assert_eq!(stopping.label.as_deref(), Some("Stopping compaction…"));
}

#[test]
fn an_unfinished_run_keeps_continue_open() {
    for (ended, kind, label) in [
        (
            RunOutcomeKind::Stopped,
            RunActivityKind::Stopped,
            "Stopped after 0:42",
        ),
        (
            RunOutcomeKind::Failed,
            RunActivityKind::Failed,
            "Failed after 0:42",
        ),
        (
            RunOutcomeKind::Interrupted,
            RunActivityKind::Failed,
            "Interrupted",
        ),
    ] {
        let view = derive_run_activity(&ActivityInput {
            last_outcome: Some(outcome(ended)),
            ..input()
        });
        assert_eq!(
            (
                view.mounted,
                view.open,
                view.kind,
                view.label.as_deref(),
                view.continuable
            ),
            (true, true, kind, Some(label), true)
        );
    }
    let stopped = Some(outcome(RunOutcomeKind::Stopped));
    let completed = derive_run_activity(&ActivityInput {
        last_outcome: Some(outcome(RunOutcomeKind::Completed)),
        ..input()
    });
    assert!(!completed.continuable);
    let waiting = derive_run_activity(&ActivityInput {
        last_outcome: stopped.clone(),
        pending: pending(),
        ..input()
    });
    assert_eq!(waiting.kind, RunActivityKind::Waiting);
    let next_run = derive_run_activity(&ActivityInput {
        last_outcome: stopped.clone(),
        sending: true,
        ..input()
    });
    assert!(!next_run.continuable);
    // The continued run stays open through its show delay.
    let ended = derive_run_activity(&ActivityInput {
        last_outcome: stopped,
        ..input()
    });
    let started = derive_run_activity(&ActivityInput {
        sending: true,
        ..input()
    });
    assert!(!started.open);
    let stable = stabilize_run_activity(
        Some(&StableRunActivity {
            view: ended,
            active_since_ms: NOW,
        }),
        started,
        NOW,
    );
    assert!(stable.view.open);
}

#[test]
fn the_label_rolls_with_how_long_nothing_changed() {
    let at = |tail, waited, turns| {
        derive_run_activity(&ActivityInput {
            sending: true,
            tail,
            active_run: Some(ActiveRun {
                turns,
                ..run(1_000)
            }),
            run_seen_ms: NOW - 10_000,
            last_change_ms: NOW - waited,
            ..input()
        })
    };
    // Quiet inside the show delay; a label after it.
    assert_eq!(at(TailPhase::Thinking, SHOW_DELAY_MS - 1, 1).label, None);
    assert_eq!(
        at(TailPhase::Thinking, SHOW_DELAY_MS, 0).label.as_deref(),
        Some("Starting…")
    );
    assert_eq!(
        at(TailPhase::Thinking, SHOW_DELAY_MS, 2).label.as_deref(),
        Some("Thinking…")
    );
    assert_eq!(
        at(TailPhase::AfterTools, SHOW_DELAY_MS, 2).label.as_deref(),
        Some("Reading results…")
    );
    // A growing block reads as thinking only after it stops for 1.5 s.
    assert_eq!(at(TailPhase::Streaming, IDLE_STREAM_MS - 1, 1).label, None);
    assert_eq!(
        at(TailPhase::Streaming, IDLE_STREAM_MS, 1).label.as_deref(),
        Some("Thinking…")
    );
    // A running tool or a parked question have their own, quiet rows.
    assert_eq!(at(TailPhase::Tool, 30_000, 1).label, None);
    let parked = at(TailPhase::AwaitingUser, 30_000, 1);
    assert_eq!(parked.label.as_deref(), Some("Waiting for you"));
    assert_eq!(parked.elapsed, None);
    assert_eq!(parked.spinner_rate, WAITING_SPINNER_RATE);
}

#[test]
fn the_row_waits_out_the_show_delay_and_the_timer_waits_three_seconds() {
    let at = |seen_ago| {
        derive_run_activity(&ActivityInput {
            sending: true,
            run_seen_ms: NOW - seen_ago,
            active_run: Some(run(seen_ago)),
            ..input()
        })
    };
    assert!(!at(SHOW_DELAY_MS - 1).open);
    assert!(at(SHOW_DELAY_MS).open);
    let view = at(0);
    assert_eq!(view.elapsed_label(NOW + TIMER_AFTER_MS - 1), None);
    assert_eq!(
        view.elapsed_label(NOW + TIMER_AFTER_MS).as_deref(),
        Some("0:03")
    );
    assert_eq!(view.elapsed_label(NOW + 65_000).as_deref(), Some("1:05"));
}

#[test]
fn the_retry_counts_down_in_whole_seconds() {
    let retry = RetryClock {
        retry_at_ms: Some(NOW + 4_200),
        delay_ms: 8_000,
        attempt: 2,
        max_retries: 5,
    };
    let view = derive_run_activity(&ActivityInput {
        sending: true,
        active_run: Some(ActiveRun {
            status: ActiveRunStatus::Retrying,
            retry: Some(retry),
            ..run(10_000)
        }),
        ..input()
    });
    assert_eq!(view.kind, RunActivityKind::Retry);
    assert_eq!(view.tone, ActivityTone::Warning);
    assert_eq!(view.label_key.as_deref(), Some("retry:2"));
    assert_eq!(
        view.label_at(NOW).as_deref(),
        Some("Provider error · retrying in 5s (2/5)")
    );
    assert_eq!(
        view.label_at(NOW + 3_300).as_deref(),
        Some("Provider error · retrying in 1s (2/5)")
    );
    assert_eq!(
        view.label_at(NOW + 4_200).as_deref(),
        Some("Retrying (2/5)…")
    );
    assert!((view.countdown_fraction(NOW + 4_000).unwrap() - 0.025).abs() < 1e-6);
    assert_eq!(view.countdown_fraction(NOW - 10_000), Some(1.0));
}

fn source(sending: bool, signature: &str) -> ActivitySource {
    ActivitySource {
        sending,
        active_run: sending.then(|| run(0)),
        last_outcome: None,
        stopping: false,
        compaction: None,
        tail: TailPhase::Thinking,
        pending: Vec::new(),
        signature: signature.into(),
    }
}

#[test]
fn a_long_run_ends_with_a_done_cue_and_a_short_one_with_nothing() {
    let mut tracker = ActivityTracker::default();
    tracker.update(&source(true, "a"), NOW);
    let done = |ms: i64| ActivitySource {
        last_outcome: Some(RunOutcome {
            run_id: "r2".into(),
            outcome: RunOutcomeKind::Completed,
            started_ms: Some(NOW),
            ended_ms: Some(NOW + ms),
        }),
        ..source(false, "b")
    };
    let end = NOW + 5_000;
    let cue = tracker.update(&done(5_000), end).clone();
    assert_eq!(cue.kind, RunActivityKind::Done);
    assert_eq!(cue.label.as_deref(), Some("Done in 0:05"));
    assert!(cue.open);
    let linger = end + DONE_LINGER_MS;
    assert!(!tracker.update(&done(5_000), linger).open);
    assert!(tracker.update(&done(5_000), linger).mounted);
    assert!(!tracker.update(&done(5_000), linger + CLOSE_MS).mounted);

    let mut tracker = ActivityTracker::default();
    tracker.update(&source(true, "a"), NOW);
    assert!(!tracker.update(&done(2_999), NOW + 3_000).open);
    assert!(!tracker.update(&done(2_999), NOW + 3_000 + CLOSE_MS).mounted);
}

#[test]
fn an_outcome_present_at_creation_is_never_replayed() {
    let mut tracker = ActivityTracker::default();
    let old = ActivitySource {
        last_outcome: Some(outcome(RunOutcomeKind::Completed)),
        ..source(false, "a")
    };
    assert!(!tracker.update(&old, NOW).mounted);
}

#[test]
fn a_label_stays_for_its_minimum_time() {
    let mut tracker = ActivityTracker::default();
    let thinking = ActivitySource {
        active_run: Some(ActiveRun { turns: 1, ..run(0) }),
        ..source(true, "a")
    };
    tracker.update(&thinking, NOW);
    let shown = tracker.update(&thinking, NOW + SHOW_DELAY_MS).clone();
    assert_eq!(shown.label.as_deref(), Some("Thinking…"));
    // Output arrives (the signature changes) and the label would drop to quiet.
    let streaming = ActivitySource {
        tail: TailPhase::Streaming,
        signature: "b".into(),
        ..thinking.clone()
    };
    let held = tracker
        .update(&streaming, NOW + SHOW_DELAY_MS + 100)
        .clone();
    assert_eq!(held.label.as_deref(), Some("Thinking…"));
    let released = tracker
        .update(&streaming, NOW + SHOW_DELAY_MS + MIN_VISIBLE_MS)
        .clone();
    assert_eq!(released.label, None);
}

#[test]
fn the_tracker_says_when_the_view_can_change_next() {
    let mut tracker = ActivityTracker::default();
    tracker.update(&source(true, "a"), NOW);
    assert_eq!(tracker.next_wake(NOW), Some(NOW + SHOW_DELAY_MS));
    assert_eq!(
        tracker.next_wake(NOW + SHOW_DELAY_MS),
        Some(NOW + IDLE_STREAM_MS)
    );
    assert_eq!(
        tracker.next_wake(NOW + IDLE_STREAM_MS),
        Some(NOW + LONG_WAIT_MS)
    );
    assert_eq!(tracker.next_wake(NOW + LONG_WAIT_MS), None);
}

#[test]
fn a_new_response_revision_changes_the_signature() {
    let run = run(0);
    assert_ne!(
        run_signature(Some(&run), "tail", 0),
        run_signature(Some(&run), "tail", 1)
    );
}

#[test]
fn elapsed_clock_formats_minutes_and_seconds() {
    assert_eq!(format_elapsed_clock(-5), "0:00");
    assert_eq!(format_elapsed_clock(61_999), "1:01");
    assert_eq!(format_elapsed_clock(600_000), "10:00");
}
