//! The web's tests of `attention-policy.ts`, `conversation-attention.ts` and
//! `presence-reporter.ts`, ported with the rules.

use std::time::Duration;
use web_time::Instant;

use serde_json::{Value, json};

use super::*;

fn summary(patch: Value) -> ConversationSummary {
    let mut row = json!({
        "id": "root", "projectId": "p1", "title": "Fix bug", "status": "idle",
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
        "childCount": 0, "paused": false, "pendingWork": false, "references": [],
        "pendingInput": null, "completedAt": null, "pinnedAt": null,
        "statusClearedAt": null, "lastUserMessageAt": null, "lastParentPromptAt": null,
        "parentConversationId": null, "parentToolCallId": null,
    });
    for (key, value) in patch.as_object().expect("a patch") {
        row[key] = value.clone();
    }
    serde_json::from_value(row).expect("summary")
}

fn input(conversation: &str, title: &str, call: &str, kind: &str) -> Value {
    json!({
        "conversationId": conversation, "conversationTitle": title,
        "toolCallId": call, "kind": kind,
    })
}

fn status(status: &str) -> ConversationSummary {
    summary(json!({ "status": status }))
}

/// The events of `rows` observed after a baseline.
fn events(baseline: ConversationSummary, rows: Vec<ConversationSummary>) -> Vec<Event> {
    let mut tracker = Tracker::default();
    tracker.seed([&baseline]);
    let now = Instant::now();
    rows.iter()
        .filter_map(|row| match tracker.observe(row, now) {
            Observed::Edge(kind) => Some(Event::new(kind, row, Some("Atlas"))),
            _ => None,
        })
        .collect()
}

#[test]
fn baseline_summaries_are_quiet() {
    let now = Instant::now();
    let mut tracker = Tracker::default();
    tracker.seed([&status("running")]);
    assert_eq!(tracker.observe(&status("running"), now), Observed::Quiet);
    let other = summary(json!({ "id": "other", "status": "failed" }));
    assert_eq!(tracker.observe(&other, now), Observed::Quiet);
    tracker.reset();
    assert_eq!(tracker.observe(&status("failed"), now), Observed::Quiet);
}

#[test]
fn a_summary_seen_before_its_list_loads_stays_the_baseline() {
    let now = Instant::now();
    let mut tracker = Tracker::default();
    tracker.observe(&status("idle"), now);
    tracker.seed([&status("running")]);
    assert_eq!(tracker.observe(&status("idle"), now), Observed::Quiet);
}

#[test]
fn each_edge_fires_once_and_repeated_approvals_fire_again() {
    let waiting = |call: &str, title: &str| {
        summary(json!({
            "status": "waiting", "title": title,
            "pendingInput": input("root", title, call, "approval"),
        }))
    };
    let events = events(
        status("idle"),
        vec![
            status("running"),
            waiting("t1", "Fix bug"),
            waiting("t1", "Fix bug"),
            waiting("t2", "Fix bug"),
            status("running"),
            status("idle"),
            status("idle"),
        ],
    );
    let text: Vec<_> = events
        .iter()
        .map(|e| (e.title.as_str(), e.body.as_str(), e.target.as_str()))
        .collect();
    assert_eq!(
        text,
        [
            ("Approval needed", "Atlas · Fix bug", "root"),
            ("Approval needed", "Atlas · Fix bug", "root"),
            ("Agent finished", "Atlas · Fix bug", "root"),
        ]
    );
}

#[test]
fn sub_agent_requests_are_labelled_and_open_the_sub_agent() {
    let events = events(
        status("running"),
        vec![summary(json!({
            "status": "running",
            "pendingInput": input("child", "Researcher", "t1", "user_input"),
        }))],
    );
    assert_eq!(events[0].title, "Researcher · question for you");
    assert_eq!(events[0].target, "child");
    assert_eq!(events[0].conversation_id, "root");
}

#[test]
fn failure_and_interruption_notify_and_pending_work_does_not_finish() {
    let events = events(
        status("running"),
        vec![
            summary(json!({ "status": "idle", "pendingWork": true })),
            status("failed"),
            status("idle"),
            status("interrupted"),
        ],
    );
    let titles: Vec<_> = events.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["Agent failed", "Agent interrupted"]);
}

#[test]
fn sub_agent_summaries_never_notify_directly() {
    let child = |status: &str| {
        summary(json!({ "id": "child", "parentConversationId": "root", "status": status }))
    };
    let events = events(
        child("running"),
        vec![child("running"), child("idle"), child("failed")],
    );
    assert!(events.is_empty());
}

#[test]
fn a_stop_silences_the_next_completion_only() {
    let now = Instant::now();
    let mut tracker = Tracker::default();
    tracker.seed([&status("running")]);
    tracker.note_stop("root", now);
    assert_eq!(tracker.observe(&status("idle"), now), Observed::Stopped);
    tracker.observe(&status("running"), now);
    assert_eq!(
        tracker.observe(&status("idle"), now),
        Observed::Edge(Kind::Finished)
    );
    // An old Stop covers nothing.
    tracker.note_stop("root", now);
    tracker.observe(&status("running"), now);
    assert_eq!(
        tracker.observe(&status("idle"), now + Duration::from_secs(31)),
        Observed::Edge(Kind::Finished)
    );
}

#[test]
fn presence_is_watching_elsewhere_or_away() {
    let now = Duration::ZERO;
    assert_eq!(classify_presence(true, now, true), Presence::Watching);
    assert_eq!(classify_presence(true, now, false), Presence::Elsewhere);
    assert_eq!(classify_presence(false, now, true), Presence::Away);
    let almost = Duration::from_millis(59_999);
    assert_eq!(classify_presence(true, almost, true), Presence::Watching);
    assert_eq!(classify_presence(true, PRESENCE_IDLE, true), Presence::Away);
}

#[test]
fn delivery_follows_presence_and_mute() {
    let decide = |presence, muted| {
        let decision = decide_delivery(presence, muted, false);
        (decision.system, decision.sound)
    };
    assert_eq!(decide(Presence::Watching, false), (false, false));
    assert_eq!(decide(Presence::Elsewhere, false), (false, true));
    assert_eq!(decide(Presence::Away, false), (true, true));
    assert_eq!(decide(Presence::Away, true), (false, false));
    let on_phone = |presence, muted| decide_delivery(presence, muted, true).system;
    assert!(on_phone(Presence::Elsewhere, false));
    assert!(!on_phone(Presence::Watching, false) && !on_phone(Presence::Elsewhere, true));
}

#[test]
fn each_kind_has_its_sound_and_urgency() {
    let kinds = [
        (Kind::Input(PendingKind::Approval), "approval"),
        (Kind::Input(PendingKind::ConfigurationBlocked), "approval"),
        (Kind::Input(PendingKind::UserInput), "question"),
        (Kind::Input(PendingKind::PlanReview), "planReview"),
        (Kind::Finished, "completed"),
        (Kind::Failed, "failed"),
        (Kind::Interrupted, "failed"),
    ];
    for (kind, event) in kinds {
        assert_eq!(kind.sound_event(), event);
    }
    assert!(Kind::Input(PendingKind::Approval).urgency() > Kind::Failed.urgency());
    assert!(Kind::Failed.urgency() > Kind::Finished.urgency());
}

#[test]
fn the_sound_throttle_allows_one_per_interval() {
    let mut throttle = SoundThrottle::default();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    assert!(throttle.try_acquire(at(0)));
    assert!(!throttle.try_acquire(at(3_999)));
    assert!(throttle.try_acquire(at(4_000)));
}

#[test]
fn presence_is_sent_on_change_and_repeated_when_forced_or_failed() {
    let mut reporter = PresenceReporter::default();
    assert!(reporter.sync((true, false), false).is_some());
    assert!(reporter.sync((true, false), false).is_none());
    assert!(reporter.sync((false, false), false).is_some());
    assert!(reporter.sync((false, true), false).is_some());
    assert!(reporter.sync((false, true), true).is_some());
    reporter.failed((false, true));
    assert!(reporter.sync((false, true), false).is_some());
}
