//! `delegation-tools.test.ts`: one lead and its sub-agents. The lead's calls are inserted as
//! user commands and its own model requests never answer, so only children take from the
//! scripted responses.

use super::fakes::{Harness, eventually, response, text, tool_call};
use crate::ports::CreateConversation;
use nerve_contracts::{
    ConversationEventType, ConversationSnapshot, ConversationStatus, LlmRepresentation,
};
use serde_json::{Value, json};

struct Lead {
    h: Harness,
    id: String,
}

struct Outcome {
    call: String,
    outcome: String,
    text: String,
    details: Value,
}

async fn lead() -> Lead {
    let h = Harness::new().await;
    let id = h.conversation().await;
    h.fakes.knobs().mute = Some(id.clone());
    Lead { h, id }
}

fn explore(name: &str, prompt: &str) -> Value {
    json!({ "assignments": [{ "name": name, "profile": "explore", "prompt": prompt }] })
}

impl Lead {
    async fn model_call(&self, tool: &str, arguments: Value) -> String {
        let call = self.h.engine.new_id("tool");
        let (id, row, name) = (self.id.clone(), call.clone(), tool.to_owned());
        self.h
            .engine
            .unit(move |unit| {
                let turn = unit.engine.new_id("turn");
                let mut message = response(json!([{
                    "type": "toolCall", "id": row, "name": name, "arguments": arguments,
                }]));
                message.as_object_mut().unwrap().remove("role");
                let source = unit.append_event(
                    &id,
                    ConversationEventType::AssistantMessage,
                    LlmRepresentation::Assistant,
                    Some(turn.clone()),
                    None,
                    message,
                )?;
                let inserted = serde_json::from_value(json!({
                    "id": row, "conversationId": id, "turnId": turn, "providerCallId": row,
                    "assistantEventId": source.id, "contentIndex": 0, "origin": "model",
                    "toolName": name, "arguments": arguments, "state": "supervising",
                    "supervision": null, "interaction": null, "executionClaim": null,
                    "updatedAt": unit.engine.now(),
                }))?;
                crate::store::tool_calls::insert(unit.db, &inserted)?;
                Ok(())
            })
            .await
            .unwrap();
        call
    }

    async fn run(&self, tool: &str, arguments: Value) -> Outcome {
        // A call of the model: its arguments stay whole in the response, and the
        // sub-agent's profile is read from there.
        let call = self.model_call(tool, arguments).await;
        self.h
            .engine
            .start_calls(std::slice::from_ref(&call))
            .await
            .unwrap();
        let response = loop {
            let responses = self.h.payloads(&self.id, "tool_call_response").await;
            if let Some(found) = responses
                .into_iter()
                .find(|response| response["toolCallId"] == call.as_str())
            {
                break found;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        };
        let text: Vec<&str> = response["agentProjection"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|block| block["text"].as_str())
            .collect();
        Outcome {
            outcome: response["outcome"].as_str().unwrap().into(),
            text: text.join("\n"),
            details: response["userProjection"]["resultPreview"]["details"].clone(),
            call,
        }
    }

    async fn snapshot(&self) -> ConversationSnapshot {
        self.h.engine.snapshot(&self.id).await.unwrap()
    }

    async fn child(&self, name: &str) -> String {
        self.snapshot()
            .await
            .children
            .into_iter()
            .find(|child| child.title == name)
            .unwrap_or_else(|| panic!("child {name}"))
            .id
    }

    /// The texts of the task notices, delivered or still queued.
    async fn notices(&self) -> Vec<String> {
        // Both in one job: a delivery moves a notice from the queue to the history.
        let id = self.id.clone();
        self.h
            .db(move |db| {
                let events = crate::store::events::since(db, &id, 0).unwrap();
                let delivered = events
                    .into_iter()
                    .map(|event| event.payload)
                    .filter(|payload| payload["subtype"] == "task_result")
                    .map(|payload| payload["text"].clone());
                let queue = crate::store::inputs::list(db, &id).unwrap();
                let queued = serde_json::to_value(queue).unwrap();
                let queued = queued.as_array().unwrap().clone();
                delivered
                    .chain(queued.into_iter().map(|row| row["content"]["text"].clone()))
                    .filter_map(|text| text.as_str().map(str::to_owned))
                    .collect()
            })
            .await
    }

    async fn status(&self, child: &str) -> ConversationStatus {
        self.h
            .engine
            .snapshot(child)
            .await
            .unwrap()
            .conversation
            .status
    }

    async fn idle(&self, name: &str) {
        let child = self.child(name).await;
        self.h
            .until(&child, |s| {
                s.conversation.status == ConversationStatus::Idle && s.queue.is_empty()
            })
            .await;
    }
}

#[tokio::test]
async fn a_child_is_created_from_its_profile_and_assigned_context_and_prompt() {
    let lead = lead().await;
    lead.h.respond(text("child report"));
    let result = lead
        .run(
            "subagent_prompt",
            json!({
                "context": "shared",
                "assignments": [{ "name": "a", "profile": "explore", "prompt": "do it" }],
            }),
        )
        .await;
    assert_eq!(result.outcome, "completed");
    assert_eq!(result.text, "a (explore): created");
    let child = lead.child("a").await;
    let initialized = lead.h.fakes.knobs().initialized.clone();
    assert_eq!(
        initialized,
        [(
            child.clone(),
            Some(lead.id.clone()),
            Some(json!({ "config": { "agentProfile": "explore" } })),
        )]
    );
    eventually!(lead.notices().await.len() == 1);
    assert_eq!(
        lead.notices().await,
        ["Sub-agent \"a\" (explore) completed.\nchild report"]
    );
    let messages = lead.h.payloads(&child, "user_message").await;
    assert_eq!(messages[0]["text"], "shared\n\ndo it");
}

#[tokio::test]
async fn follow_ups_do_not_resolve_or_apply_the_profile_again() {
    let lead = lead().await;
    lead.h.respond(text("first"));
    let created = lead.run("subagent_prompt", explore("a", "do it")).await;
    assert_eq!(created.outcome, "completed");
    lead.idle("a").await;
    lead.h.fakes.knobs().resolve_error = Some("Profile was removed".into());
    for assignment in [
        json!({ "name": "a", "profile": "explore", "prompt": "again" }),
        json!({ "name": "a", "prompt": "without profile" }),
    ] {
        lead.h.respond(text("follow-up"));
        let result = lead
            .run("subagent_prompt", json!({ "assignments": [assignment] }))
            .await;
        assert_eq!(result.outcome, "completed", "{}", result.text);
        assert!(result.text.contains("follow-up queued"), "{}", result.text);
        lead.idle("a").await;
    }
    assert_eq!(lead.h.fakes.knobs().initialized.len(), 1);
}

#[tokio::test]
async fn a_bad_batch_is_rejected_whole_with_every_reason() {
    let lead = lead().await;
    lead.h.fakes.knobs().profiles = vec!["explore".into(), "developer".into()];
    let result = lead
        .run(
            "subagent_prompt",
            json!({ "assignments": [
                { "name": "x", "profile": "explore", "prompt": "p" },
                { "name": "X", "profile": "explore", "prompt": "p" },
                { "name": "y", "prompt": "p" },
                { "name": "z", "profile": "nope", "prompt": "p" },
            ] }),
        )
        .await;
    assert_eq!(result.outcome, "failed");
    for reason in [
        "X: duplicate name",
        "y: profile is required",
        "z: Unknown profile \"nope\"",
    ] {
        assert!(result.text.contains(reason), "{}", result.text);
    }
    let rejected = result.details["assignments"].as_array().unwrap();
    let names: Vec<&Value> = rejected.iter().map(|item| &item["name"]).collect();
    assert_eq!(names, ["x", "X", "y", "z"]);
    for item in rejected {
        assert_eq!(item["disposition"], "rejected");
        assert!(item["reason"].as_str().unwrap().contains("Unknown profile"));
    }
    assert!(lead.snapshot().await.children.is_empty());
    assert!(lead.h.fakes.knobs().initialized.is_empty());
}

#[tokio::test]
async fn follow_ups_queue_resume_stopped_children_and_refuse_another_profile() {
    let lead = lead().await;
    lead.h.respond(text("first"));
    lead.run("subagent_prompt", explore("a", "do it")).await;
    eventually!(lead.notices().await.len() == 1);
    lead.idle("a").await;
    let id = lead.child("a").await;

    lead.h.respond(text("second"));
    let follow_up = lead.run("subagent_prompt", explore("A", "again")).await;
    assert_eq!(follow_up.text, "A (explore): follow-up queued (idle)");
    eventually!(lead.notices().await.len() == 2);
    assert!(lead.notices().await[1].ends_with("completed.\nsecond"));
    lead.idle("a").await;

    let events = lead.h.events(&id).await.len();
    let mismatch = lead
        .run(
            "subagent_prompt",
            json!({ "assignments": [{ "name": "a", "profile": "developer", "prompt": "nope" }] }),
        )
        .await;
    assert_eq!(mismatch.outcome, "failed");
    assert!(
        mismatch
            .text
            .contains("is a explore sub-agent; profile developer does not match"),
        "{}",
        mismatch.text
    );
    assert_eq!(lead.h.events(&id).await.len(), events);

    lead.h.engine.stop(&id).await.unwrap();
    let paused = lead.h.engine.snapshot(&id).await.unwrap();
    assert!(paused.conversation.paused);
    lead.h.respond(text("third"));
    let resumed = lead.run("subagent_prompt", explore("a", "wake up")).await;
    assert_eq!(resumed.text, "a (explore): follow-up queued (resumed)");
    let snapshot = lead.h.engine.snapshot(&id).await.unwrap();
    assert!(!snapshot.conversation.paused);
    eventually!(lead.notices().await.len() == 3);
    assert!(lead.notices().await[2].ends_with("completed.\nthird"));
}

#[tokio::test]
async fn a_user_stop_notifies_and_a_stop_by_the_lead_does_not() {
    let lead = lead().await;
    // One at a time: concurrent turns would share the scripted responses.
    for name in ["b", "c", "d"] {
        lead.run("subagent_prompt", explore(name, "work")).await;
        let child = lead.child(name).await;
        eventually!(lead.status(&child).await == ConversationStatus::Running);
    }
    lead.h.engine.stop(&lead.child("b").await).await.unwrap();
    eventually!(lead.notices().await.len() == 1);
    assert!(
        lead.notices().await[0].starts_with("Sub-agent \"b\" (explore) was stopped by the user.")
    );

    let stopped = lead
        .run("subagent_stop", json!({ "names": ["c", "ghost"] }))
        .await;
    assert_eq!(stopped.text, "c: stopped\nghost: not found");
    let results = &stopped.details["results"];
    assert_eq!(results[0]["outcome"], "stopped");
    assert!(results[0]["runMs"].as_u64().is_some());
    assert_eq!(
        results[1],
        json!({ "name": "ghost", "outcome": "not_found" })
    );
    assert_eq!(lead.notices().await.len(), 1);

    lead.h.engine.stop(&lead.id).await.unwrap();
    let child = lead.child("d").await;
    let snapshot = lead.h.engine.snapshot(&child).await.unwrap();
    assert!(snapshot.conversation.paused);
    assert_eq!(lead.notices().await.len(), 1);
}

#[tokio::test]
async fn failed_executions_and_waiting_background_commands_are_reported() {
    let lead = lead().await;
    let mut failure = response(json!([]));
    failure["stopReason"] = "error".into();
    failure["errorMessage"] = "boom".into();
    lead.h.respond(failure);
    lead.run("subagent_prompt", explore("f", "p")).await;
    eventually!(lead.notices().await.len() == 1);

    lead.h.respond(tool_call(
        "call",
        "echo",
        json!({ "background": true, "command": "pnpm test" }),
    ));
    lead.h.respond(text("partial"));
    lead.run(
        "subagent_prompt",
        json!({ "assignments": [{ "name": "w", "profile": "waiter", "prompt": "p" }] }),
    )
    .await;
    eventually!(lead.notices().await.len() == 2);
    let notices = lead.notices().await;
    assert!(
        notices[0].starts_with("Sub-agent \"f\" (explore) failed: ") && notices[0].contains("boom"),
        "{}",
        notices[0]
    );
    let waiting = "Sub-agent \"w\" (waiter) is waiting on 1 background command and accepts \
                   follow-ups:\n\"pnpm test\" running ";
    assert!(notices[1].starts_with(waiting), "{}", notices[1]);
    assert!(notices[1].ends_with("s\npartial"), "{}", notices[1]);
}

#[tokio::test]
async fn a_long_final_response_is_cut_and_spilled_to_a_report_file() {
    let lead = lead().await;
    let long = "x".repeat(50 * 1024 + 4000);
    lead.h.respond(text(&long));
    lead.run("subagent_prompt", explore("a", "do it")).await;
    eventually!(lead.notices().await.len() == 1);
    let id = lead.child("a").await;
    let notice = lead.notices().await.remove(0);
    let (_, path) = notice
        .split_once("[Showing the first 50.0 KB of 53.9 KB; 3.9 KB omitted. Full response: ")
        .expect("the truncation note");
    let path = std::path::PathBuf::from(path.strip_suffix(']').unwrap());
    assert!(path.starts_with(lead.h.data_dir.join(format!("conversations/{id}/reports"))));
    assert_eq!(path.extension().unwrap(), "md");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), long);
    assert!(notice.len() < long.len());
    lead.idle("a").await;
    let status = lead.run("subagent_status", json!({ "name": "a" })).await;
    let ending = format!("Full response: {}]", path.display());
    assert!(status.text.ends_with(&ending));
    let start = format!("Final response:\n{}", "x".repeat(1000));
    assert!(status.text.contains(&start));
}

#[tokio::test]
async fn status_lists_children_and_shows_answers_or_recent_activity() {
    let lead = lead().await;
    lead.h.fakes.knobs().tools = vec!["echo", "read"];
    lead.h.respond(text("answer"));
    lead.run("subagent_prompt", explore("e", "quick")).await;
    eventually!(lead.notices().await.len() == 1);
    lead.idle("e").await;
    lead.h.respond(tool_call(
        "call_read",
        "read",
        json!({ "path": "src/a.ts" }),
    ));
    lead.run("subagent_prompt", explore("g", "long")).await;
    let busy = lead.child("g").await;
    eventually!(
        !lead
            .h
            .payloads(&busy, "tool_call_response")
            .await
            .is_empty()
    );

    let list = lead.run("subagent_status", json!({})).await;
    let line = |name: &str| {
        list.text
            .lines()
            .find(|line| line.starts_with(&format!("{name} · ")))
            .unwrap_or_else(|| panic!("{}", list.text))
            .to_owned()
    };
    let running = line("g");
    assert!(
        running.starts_with("g · explore · running · ctx "),
        "{running}"
    );
    assert!(running.contains(" · active ") && running.ends_with("s ago"));
    let done = line("e");
    assert!(done.starts_with("e · explore · idle · ctx "), "{done}");
    assert!(
        !done.contains("active") && done.ends_with("s ago"),
        "{done}"
    );

    let idle = lead.run("subagent_status", json!({ "name": "e" })).await;
    assert!(idle.text.starts_with("e · explore · "), "{}", idle.text);
    assert!(idle.text.contains(" · idle · ctx "));
    assert!(idle.text.ends_with("\nFinal response:\nanswer"));

    let active = lead.run("subagent_status", json!({ "name": "g" })).await;
    assert!(active.text.contains("· running · "), "{}", active.text);
    assert!(active.text.contains(" · run "));
    assert!(active.text.ends_with("\nRecent activity:\n✓ read src/a.ts"));
}

#[tokio::test]
async fn sub_agents_reject_user_input() {
    let h = Harness::new().await;
    let parent = h.conversation().await;
    let child = h
        .engine
        .create_conversation(CreateConversation {
            project_id: h.project_id.clone(),
            parent_conversation_id: Some(parent),
            ..CreateConversation::default()
        })
        .await
        .unwrap()
        .conversation
        .id;
    let input = serde_json::from_value(json!({
        "conversationId": child, "inputId": "input_user", "text": "hello", "source": "user",
    }))
    .unwrap();
    let error = h.engine.submit_input(input).await.unwrap_err();
    assert!(error.message.contains("do not accept user input"));
}

#[tokio::test]
async fn previews_keep_the_details_of_create_status_follow_up_and_stop() {
    let lead = lead().await;
    lead.h.respond(text("first"));
    let created = lead.run("subagent_prompt", explore("a", "do it")).await;
    let id = lead.child("a").await;
    assert_eq!(
        created.details["assignments"],
        json!([{ "name": "a", "profile": "explore", "disposition": "created", "agentId": id }])
    );
    lead.idle("a").await;
    let status = lead.run("subagent_status", json!({})).await;
    let agent = &status.details["agents"][0];
    assert_eq!(agent["name"], "a");
    assert_eq!(agent["agentId"], id.as_str());
    assert_eq!(agent["state"], "idle");
    assert!(agent["contextPercent"].as_u64().is_some(), "{agent}");
    let at = agent["lastActivityAt"].as_str().unwrap();
    assert!(nerve_compat::date::parse(at).is_some());
    lead.h.respond(text("again"));
    let follow_up = lead
        .run(
            "subagent_prompt",
            json!({ "assignments": [{ "name": "a", "prompt": "again" }] }),
        )
        .await;
    assert_eq!(
        follow_up.details["assignments"][0]["disposition"],
        "follow_up"
    );
    lead.idle("a").await;
    let stopped = lead
        .run("subagent_stop", json!({ "names": ["a", "unknown"] }))
        .await;
    assert_eq!(
        stopped.details["results"],
        json!([
            { "name": "a", "outcome": "already_idle" },
            { "name": "unknown", "outcome": "not_found" },
        ])
    );
}

#[tokio::test]
async fn a_failed_stop_keeps_its_outcome_and_reason_per_name() {
    let lead = lead().await;
    lead.run("subagent_prompt", explore("a", "do it")).await;
    let child = lead.child("a").await;
    eventually!(lead.status(&child).await == ConversationStatus::Running);
    let trigger = format!(
        "CREATE TRIGGER stuck BEFORE INSERT ON conversation_event \
         WHEN NEW.conversation_id = '{child}' BEGIN SELECT RAISE(ABORT, 'cannot stop'); END"
    );
    lead.h
        .engine
        .unit(move |unit| Ok(unit.db.execute_batch(&trigger)?))
        .await
        .unwrap();
    let result = lead.run("subagent_stop", json!({ "names": ["a"] })).await;
    let stopped = &result.details["results"][0];
    assert_eq!(stopped["outcome"], "failed");
    assert!(stopped["reason"].as_str().unwrap().contains("cannot stop"));
    assert!(stopped["runMs"].as_u64().is_some());
}

#[tokio::test]
async fn a_follow_up_initializes_a_child_that_a_crash_left_half_created() {
    let lead = lead().await;
    lead.h.respond(text("first"));
    let created = lead.run("subagent_prompt", explore("a", "do it")).await;
    eventually!(lead.notices().await.len() == 1);
    // What a crash between insert and initialization leaves: the row only.
    let half = lead
        .h
        .engine
        .create_conversation(CreateConversation {
            project_id: lead.h.project_id.clone(),
            parent_conversation_id: Some(lead.id.clone()),
            parent_tool_call_id: Some(created.call.clone()),
            title: Some("half".into()),
            ..CreateConversation::default()
        })
        .await
        .unwrap()
        .conversation
        .id;
    lead.h.respond(text("second"));
    let follow_up = lead.run("subagent_prompt", explore("half", "again")).await;
    assert_eq!(follow_up.outcome, "completed", "{}", follow_up.text);
    let last = lead.h.fakes.knobs().initialized.last().cloned().unwrap();
    assert_eq!(
        last,
        (
            half,
            Some(lead.id.clone()),
            Some(json!({ "config": { "agentProfile": "explore" } })),
        )
    );
}
