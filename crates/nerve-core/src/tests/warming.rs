//! `cache-warmer.test.ts` and `cache-warming-lifecycle.test.ts`. The engine runs on real
//! database threads, so the delays are short real ones.

use super::fakes::{Harness, eventually, text};
use crate::ports::{ModelRequest, ResolvedModel, WarmingLimits};
use nerve_contracts::{CacheWarmingMode, ConversationStatus};
use serde_json::{Value, json};
use std::time::Duration;

const DELAY: u64 = 20;

fn plan(delay: u64) -> Value {
    json!({ "replayable": true, "ttlMs": 60_000, "delayMs": delay })
}

struct Warm {
    h: Harness,
    id: String,
}

/// An idle root conversation in the given warming mode.
async fn warm(mode: &'static str) -> Warm {
    let h = Harness::new().await;
    {
        let mut knobs = h.fakes.knobs();
        knobs.warm_mode = Some(mode);
        knobs.warm_plan = Some(plan(DELAY));
    }
    let id = h.conversation().await;
    Warm { h, id }
}

fn request(id: &str) -> ModelRequest {
    ModelRequest {
        resolved: ResolvedModel {
            model: json!({}),
            ..ResolvedModel::default()
        },
        system_prompt: "system".into(),
        messages: vec![json!({ "role": "user", "content": "Hi" })],
        tools: Vec::new(),
        reasoning: None,
        session_id: Some(id.into()),
        max_tokens: None,
        disable_continuation: false,
    }
}

impl Warm {
    /// Records an answered real request of a conversation.
    fn record(&self, id: &str) {
        let mode = self.h.fakes.knobs().warm_mode.unwrap();
        let mode: CacheWarmingMode = serde_json::from_value(json!(mode)).unwrap();
        let mut answer = text("done");
        answer["usage"]["cacheWrite"] = 150_000.into();
        self.h
            .engine
            .record_warming(id, mode, &super::fakes::model(), &request(id), &answer);
    }

    fn sent(&self) -> usize {
        self.h.fakes.knobs().warms.len()
    }

    async fn persisted(&self) -> usize {
        self.h.payloads(&self.id, "system_event").await.len()
    }
}

/// Long enough for several refreshes to have been due.
async fn several_delays() {
    tokio::time::sleep(Duration::from_millis(DELAY * 6)).await;
}

#[tokio::test]
async fn a_refresh_replays_the_request_and_keeps_going() {
    let w = warm("idle").await;
    w.record(&w.id);
    assert_eq!(w.sent(), 0);
    eventually!(w.sent() >= 2);
    let (sent, _) = w.h.fakes.knobs().warms[0].clone();
    assert_eq!(sent.session_id.as_deref(), Some(w.id.as_str()));
    assert_eq!(sent.messages, request(&w.id).messages);
    assert_eq!(sent.system_prompt, "system");
    eventually!(w.persisted().await >= 1);
    let event = w.h.payloads(&w.id, "system_event").await.remove(0);
    assert_eq!(event["subtype"], "cache_warm");
    assert!(event["usage"].is_object());
    w.h.engine.cancel_warming(&w.id);
}

#[tokio::test]
async fn a_real_request_cancels_the_timer_and_the_refresh_in_flight() {
    let w = warm("idle").await;
    w.h.fakes.knobs().hold_warm = true;
    w.record(&w.id);
    eventually!(w.sent() == 1);
    w.h.engine.cancel_warming(&w.id);
    assert!(w.h.fakes.knobs().warms[0].1.is_cancelled());
    w.h.fakes.finish_executions();
    several_delays().await;
    assert_eq!(w.persisted().await, 0);
    assert_eq!(w.sent(), 1);
    w.record(&w.id);
    w.h.engine.cancel_warming(&w.id);
    several_delays().await;
    assert_eq!(w.sent(), 1);
}

#[tokio::test]
async fn the_phase_and_mode_are_read_again_when_a_refresh_is_due() {
    let paused = warm("streaming").await;
    paused.h.engine.pause(&paused.id).await.unwrap();
    paused.record(&paused.id);
    // Idle, in a mode that warms only while work goes on.
    let idle = warm("streaming").await;
    idle.record(&idle.id);
    let off = warm("idle").await;
    off.record(&off.id);
    off.h.fakes.knobs().warm_mode = Some("off");
    several_delays().await;
    assert_eq!((paused.sent(), idle.sent(), off.sent()), (0, 0, 0));
    let kept = warm("idle").await;
    kept.record(&kept.id);
    eventually!(kept.sent() >= 1);
    kept.h.engine.cancel_warming(&kept.id);
}

#[tokio::test]
async fn refreshes_stop_at_the_maximum_age_of_the_real_request() {
    let w = warm("idle").await;
    w.record(&w.id);
    eventually!(w.sent() >= 1);
    // Set only now: on a slow machine the first refresh may come after this age.
    w.h.fakes.knobs().warm_limits = Some(WarmingLimits {
        max_age_ms: DELAY * 4,
        max_idle_age_ms: DELAY * 4,
    });
    eventually!(!w.h.engine.is_warming(&w.id));
}

#[tokio::test]
async fn requests_that_cannot_be_replayed_or_have_no_lifetime_are_skipped() {
    for plan in [
        json!({ "replayable": false, "ttlMs": 60_000, "delayMs": DELAY }),
        json!({ "replayable": true }),
    ] {
        let w = warm("idle").await;
        w.h.fakes.knobs().warm_plan = Some(plan);
        w.record(&w.id);
        several_delays().await;
        assert_eq!(w.sent(), 0);
    }
}

#[tokio::test]
async fn a_changed_model_or_a_failed_refresh_ends_the_warming() {
    let changed = warm("idle").await;
    changed.h.fakes.knobs().warm_model = Some("other".into());
    changed.record(&changed.id);
    let failed = warm("idle").await;
    failed.h.fakes.knobs().warm_error = true;
    failed.record(&failed.id);
    eventually!(!changed.h.engine.is_warming(&changed.id));
    eventually!(!failed.h.engine.is_warming(&failed.id));
    assert_eq!(changed.sent(), 0);
    assert_eq!(failed.sent(), 1);
    assert_eq!(failed.persisted().await, 0);
}

#[tokio::test]
async fn refreshes_in_flight_are_capped() {
    let w = warm("idle").await;
    w.h.fakes.knobs().hold_warm = true;
    for id in [
        w.id.clone(),
        w.h.conversation().await,
        w.h.conversation().await,
    ] {
        w.record(&id);
    }
    eventually!(w.sent() == 2);
    several_delays().await;
    assert_eq!(w.sent(), 2);
    w.h.fakes.finish_executions();
    eventually!(w.sent() >= 3);
    w.h.fakes.knobs().hold_warm = false;
    w.h.engine.close_warming();
    w.h.fakes.finish_executions();
}

#[tokio::test]
async fn an_idle_conversation_is_refreshed_without_reordering_it_until_the_next_request() {
    let w = warm("idle").await;
    let h = &w.h;
    let id = &w.id;
    // Each refresh waits for the test, so a slow machine cannot fit in another one.
    h.fakes.knobs().hold_warm = true;
    let answer = |words: &str| {
        let mut answer = text(words);
        answer["usage"]["input"] = 100.into();
        answer
    };
    let answered = async |count: u64| {
        eventually!(
            serde_json::to_value(h.engine.usage(id).await.unwrap()).unwrap()["own"]["responseCount"]
                == count
        );
        h.until(id, |s| s.conversation.status == ConversationStatus::Idle)
            .await
    };
    h.respond(answer("First"));
    h.prompt(id, "in_1", "Hi").await;
    let before = answered(1).await.conversation.updated_at;
    eventually!(w.sent() == 1);
    h.fakes.finish_executions();
    // The next refresh starts only after the first is stored.
    eventually!(w.sent() == 2);
    let events = h.events(id).await;
    let warmed = events.last().unwrap();
    assert_eq!(warmed.payload["subtype"], "cache_warm");
    let snapshot = h.engine.snapshot(id).await.unwrap();
    assert_eq!(snapshot.conversation.updated_at, before);
    let tree = h.engine.tree(id).await.unwrap();
    assert!(tree.iter().all(|node| node.id != warmed.id));
    let usage = serde_json::to_value(h.engine.usage(id).await.unwrap()).unwrap();
    assert_eq!(usage["own"]["responseCount"], 1);
    assert_eq!(usage["own"]["cacheWarmCount"], 1);

    // The next real request ends the refresh in flight.
    h.respond(answer("Second"));
    h.prompt(id, "in_2", "Again").await;
    answered(2).await;
    assert!(h.fakes.knobs().warms[1].1.is_cancelled());

    // A changed mode applies when a refresh is due. Nothing runs between these lines.
    w.record(id);
    h.fakes.knobs().warm_mode = Some("streaming");
    let sent = w.sent();
    eventually!(!h.engine.is_warming(id));
    assert_eq!(w.sent(), sent);

    // A lead keeps warming while a sub-agent still works.
    let child = h.child(id).await;
    h.engine
        .unit(move |unit| unit.start_execution(&child))
        .await
        .unwrap();
    w.record(id);
    eventually!(w.sent() > sent);
    assert_eq!(
        h.fakes.knobs().warms[sent].0.session_id.as_deref(),
        Some(id.as_str())
    );
    h.engine.cancel_warming(id);
}
