//! The engine runs on the real clock; the looks are given times ahead of it.

use super::Watch;
use crate::ports::CheckInTimes;
use crate::store::events::{self, NewEvent};
use crate::tests::fakes::{Harness, eventually, text, tool_call};
use crate::unit::Unit;
use nerve_contracts::{
    ConversationEventType, ConversationSnapshot, ConversationStatus, LlmRepresentation,
};
use serde_json::{Value, json};
use std::time::Duration;

const MINUTE: i64 = 60_000;

struct Fixture {
    h: Harness,
    watch: Watch,
    start: i64,
    /// Minutes after the start of the last look.
    at: i64,
}

fn settled(snapshot: &ConversationSnapshot) -> bool {
    snapshot.conversation.status == ConversationStatus::Idle
        && snapshot.queue.is_empty()
        && snapshot.tool_calls.is_empty()
}

impl Fixture {
    async fn new() -> Fixture {
        let h = Harness::new().await;
        let minutes = |count: u64| Duration::from_secs(count * 60);
        h.fakes.knobs().check_in_times = Some(CheckInTimes {
            command: minutes(20),
            subagent_silent: minutes(10),
            subagent_run: minutes(30),
        });
        let start = h.engine.now_ms();
        let watch = h.engine.check_in(Watch::default(), start).await;
        Fixture {
            h,
            watch,
            start,
            at: 0,
        }
    }

    /// A conversation that waits for a background command.
    async fn command(&self, arguments: Value) -> String {
        let id = self.h.conversation().await;
        self.h.respond(tool_call("call", "echo", arguments));
        self.h.respond(text("waiting"));
        self.h.prompt(&id, "input", "go").await;
        self.h
            .until(&id, |s| s.last_sequence >= 6 && settled(s))
            .await;
        id
    }

    /// A conversation that waits for a sub-agent whose model never answers.
    async fn sub_agent(&self) -> (String, String) {
        let h = &self.h;
        let id = h.conversation().await;
        h.respond(text("waiting"));
        h.prompt(&id, "input", "delegate").await;
        h.until(&id, |s| s.last_sequence >= 4 && settled(s)).await;
        let child = h.child(&id).await;
        h.fakes.knobs().mute = Some(child.clone());
        let input = serde_json::from_value(json!({
            "conversationId": child, "inputId": "input_child", "text": "Work",
            "source": "parent_conversation", "senderConversationId": id,
        }))
        .unwrap();
        h.engine.submit_input(input).await.unwrap();
        eventually!(h.fakes.requests.lock().unwrap().len() == 2);
        (id, child)
    }

    /// Something that happens in a conversation at `minute`.
    async fn event(&self, id: &str, minute: i64, kind: ConversationEventType, payload: Value) {
        let at = nerve_compat::date::to_iso_string(self.start + minute * MINUTE).unwrap();
        let event = NewEvent {
            id: self.h.engine.new_id("evt"),
            conversation_id: id.to_owned(),
            previous_event_id: None,
            kind,
            llm_representation: match kind {
                ConversationEventType::AssistantMessage => LlmRepresentation::Assistant,
                ConversationEventType::UserMessage => LlmRepresentation::User,
                _ => LlmRepresentation::None,
            },
            turn_id: None,
            input_id: None,
            payload,
            created_at: at,
        };
        let work = move |unit: &mut Unit<'_>| events::append(unit.db, event).map(drop);
        self.h.engine.unit(work).await.unwrap();
    }

    /// Looks once a minute up to `minute`, answers each check-in and returns when they came.
    async fn until(&mut self, id: &str, minute: i64) -> Vec<i64> {
        let mut found = Vec::new();
        while self.at < minute {
            self.at += 1;
            let before = self.notices(id).await.len();
            if self.look().await {
                found.push(self.at);
                self.h.respond(text("still running"));
                eventually!(self.notices(id).await.len() > before);
                self.h.until(id, settled).await;
            }
        }
        found
    }

    /// Whether the look sent a check-in.
    async fn look(&mut self) -> bool {
        let now = self.start + self.at * MINUTE + 5_000;
        let watch = std::mem::take(&mut self.watch);
        self.watch = self.h.engine.check_in(watch, now).await;
        self.watch.sent.values().any(|sent| sent.last == now)
    }

    /// The texts of the delivered check-ins.
    async fn notices(&self, id: &str) -> Vec<String> {
        let events = self.h.payloads(id, "system_event").await;
        events
            .iter()
            .filter(|event| event["producer"] == "background-check-in")
            .map(|event| event["text"].as_str().unwrap().to_owned())
            .collect()
    }
}

#[tokio::test]
async fn an_overdue_command_wakes_the_idle_agent_and_the_wait_doubles() {
    let mut f = Fixture::new().await;
    let id = f
        .command(json!({ "background": true, "command": "make  all" }))
        .await;
    assert!(f.until(&id, 19).await.is_empty());
    assert_eq!(f.until(&id, 20).await, [20]);
    let notices = f.notices(&id).await;
    let bash = &f.h.engine.snapshot(&id).await.unwrap().async_bash[0].id;
    assert_eq!(
        notices,
        [format!(
            "Check whether this background work is still making progress:\n\
            - Command {bash} \"make all\": running 20m, last output 20m ago"
        )]
    );
    let sent = serde_json::to_string(
        f.h.fakes.requests.lock().unwrap()[2]
            .messages
            .last()
            .unwrap(),
    )
    .unwrap();
    assert!(sent.contains("<harness_event>"), "{sent}");
    assert_eq!(f.until(&id, 60).await, [60]);
    assert_eq!(f.until(&id, 141).await, [140]);
}

#[tokio::test]
async fn servers_and_commands_of_a_stopped_or_busy_conversation_are_left_alone() {
    let mut f = Fixture::new().await;
    let server = f
        .command(json!({ "background": true, "command": "serve", "ready": "up" }))
        .await;
    assert!(f.until(&server, 45).await.is_empty());

    let mut f = Fixture::new().await;
    let id = f
        .command(json!({ "background": true, "command": "make" }))
        .await;
    // The model does not answer, so the agent is at work.
    f.h.prompt(&id, "more", "and?").await;
    assert!(f.until(&id, 45).await.is_empty());
    f.h.respond(text("answer"));
    f.h.until(&id, settled).await;
    let row = id.clone();
    let pause = |paused: bool| {
        let row = row.clone();
        f.h.engine.unit(move |unit| {
            crate::store::conversations::modify(unit.db, &row, |c| c.paused = paused).map(drop)
        })
    };
    pause(true).await.unwrap();
    assert!(f.until(&id, 50).await.is_empty());
}

#[tokio::test]
async fn time_asleep_does_not_count_and_off_means_off() {
    let mut f = Fixture::new().await;
    let id = f
        .command(json!({ "background": true, "command": "make" }))
        .await;
    assert!(f.until(&id, 5).await.is_empty());
    f.at = 600;
    assert!(!f.look().await);
    let times = f.h.fakes.knobs().check_in_times.take();
    assert!(f.until(&id, 630).await.is_empty());
    f.h.fakes.knobs().check_in_times = times;
    // On again, the wait starts over at the next look.
    assert_eq!(f.until(&id, 655).await, [651]);
}

#[tokio::test]
async fn a_sub_agent_is_checked_when_it_is_silent_or_runs_long() {
    let mut f = Fixture::new().await;
    let (id, child) = f.sub_agent().await;
    // A cache refresh is not a step.
    let warm = json!({
        "subtype": "cache_warm", "usage": text(".")["usage"],
        "api": "fake", "provider": "fake", "model": "model",
    });
    f.event(&child, 8, ConversationEventType::SystemEvent, warm)
        .await;
    assert_eq!(f.until(&id, 34).await, [10, 30]);
    let first = &f.notices(&id).await[0];
    assert!(
        first.ends_with("\": running 10m, last step 10m ago"),
        "{first}"
    );
    // A step starts the silence over, not the run time.
    let mut said = text("found it");
    said.as_object_mut().unwrap().remove("role");
    f.event(&child, 35, ConversationEventType::AssistantMessage, said)
        .await;
    assert_eq!(f.until(&id, 49).await, [45]);
    // Another prompt starts both over.
    let prompt = json!({
        "text": "more", "originalText": "more", "source": "parent_conversation",
        "acceptedAt": f.h.engine.now(), "senderConversationId": id,
    });
    f.event(&child, 50, ConversationEventType::UserMessage, prompt)
        .await;
    assert_eq!(f.until(&id, 100).await, [60, 80]);
    let last = f.notices(&id).await.pop().unwrap();
    assert!(
        last.ends_with("\": running 30m, last step 30m ago"),
        "{last}"
    );
}
