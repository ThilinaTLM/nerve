//! `conversation-fork.test.ts`.

use super::fakes::{Harness, text};
use crate::assets::NewAsset;
use crate::context::projection::{ProjectionOptions, build_model_messages};
use crate::ports::CreateConversation;
use crate::store::{self, events::NewEvent};
use crate::{Event, HistoryPage};
use nerve_contracts::{
    AssetCategory, ConversationEventType as Kind, ConversationStatus, LlmRepresentation,
};
use serde_json::{Value, json};

const AT: &str = "2026-10-10T00:00:00.000Z";

struct Fixture {
    h: Harness,
    result_asset: String,
}

async fn append(h: &Harness, id: &str, previous: Option<&str>, kind: Kind, payload: Value) {
    let llm = match kind {
        Kind::AssistantMessage => LlmRepresentation::Assistant,
        Kind::ToolCallResponse => LlmRepresentation::ToolResult,
        _ => LlmRepresentation::User,
    };
    let event = NewEvent {
        id: id.into(),
        conversation_id: "src".into(),
        previous_event_id: previous.map(|previous| Some(previous.to_owned())),
        kind,
        llm_representation: llm,
        turn_id: (kind != Kind::UserMessage).then(|| "turn1".into()),
        input_id: None,
        payload,
        created_at: AT.into(),
    };
    h.engine
        .unit(move |unit| store::events::append(unit.db, event))
        .await
        .unwrap();
}

fn user(text: &str) -> Value {
    json!({ "text": text, "originalText": text, "source": "user", "senderConversationId": null })
}

fn assistant(content: Value, stop: &str) -> Value {
    json!({
        "content": content,
        "usage": {
            "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 0,
            "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 },
        },
        "stopReason": stop, "api": "test", "provider": "test", "model": "test",
    })
}

fn response(call: &str, tool: &str, index: u64, assets: &[&str], text: &str) -> Value {
    json!({
        "toolCallId": call, "providerCallId": format!("provider{}", index + 1),
        "toolName": tool, "arguments": {}, "origin": "model",
        "assistantEventId": "evt_assistant", "contentIndex": index, "outcome": "completed",
        "agentProjection": [{ "type": "text", "text": text }],
        "userProjection": { "argsPreview": {}, "resultPreview": {} },
        "supervision": null, "interactionResolution": null, "resolutionRequestId": null,
        "assetIds": assets,
    })
}

fn write(h: &Harness, path: &str, content: &str) {
    let path = h.data_dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// `src` with a path to `evt_end`, a side branch as its head and the sub-agent `kid`.
async fn fixture() -> Fixture {
    let h = Harness::new().await;
    for (id, parent, title) in [("src", None, "Plan"), ("kid", Some("src"), "explore-auth")] {
        h.engine
            .create_conversation(CreateConversation {
                id: Some(id.into()),
                project_id: h.project_id.clone(),
                parent_conversation_id: parent.map(str::to_owned),
                parent_tool_call_id: parent.map(|_| "sub1".into()),
                title: Some(title.into()),
                ..CreateConversation::default()
            })
            .await
            .unwrap();
    }
    write(&h, "conversations/kid/reports/exec1.md", "full report");
    write(&h, "conversations/src/quick-script/notes.txt", "scratch");
    write(
        &h,
        "conversations/src/tool-calls/tool1/files/out.txt",
        "artifact",
    );
    append(&h, "evt_user", None, Kind::UserMessage, user("hello")).await;
    let calls = json!([
        { "type": "toolCall", "id": "provider1", "name": "read", "arguments": {} },
        { "type": "toolCall", "id": "provider2", "name": "subagent_prompt", "arguments": {} },
    ]);
    let calls = assistant(calls, "toolUse");
    append(&h, "evt_assistant", None, Kind::AssistantMessage, calls).await;
    let asset = h
        .engine
        .write_asset(
            NewAsset {
                conversation_id: "src".into(),
                tool_call_id: Some("tool1".into()),
                async_bash_id: None,
                category: AssetCategory::Payload,
                logical_path: "conversations/src/tool-calls/tool1/result.json".into(),
                media_type: None,
            },
            br#"{"ok":true}"#.to_vec(),
        )
        .await
        .unwrap();
    let data = h.data_dir.display().to_string();
    let seen = format!("see {data}/conversations/src/tool-calls/tool1/files/out.txt");
    let read = response("tool1", "read", 0, &[&asset.id], &seen);
    append(&h, "evt_read", None, Kind::ToolCallResponse, read).await;
    let id = asset.id.clone();
    h.engine
        .unit(move |unit| {
            unit.db
                .execute("UPDATE asset SET event_id = 'evt_read' WHERE id = ?", [&id])?;
            Ok(())
        })
        .await
        .unwrap();
    let report = format!("Full response: {data}/conversations/kid/reports/exec1.md");
    let sub = response("sub1", "subagent_prompt", 1, &[], &report);
    append(&h, "evt_sub", None, Kind::ToolCallResponse, sub).await;
    let done = assistant(json!([{ "type": "text", "text": "done" }]), "stop");
    append(&h, "evt_end", None, Kind::AssistantMessage, done).await;
    let side = user("another idea");
    append(&h, "evt_side", Some("evt_read"), Kind::UserMessage, side).await;
    Fixture {
        h,
        result_asset: asset.id,
    }
}

/// The path of the head, oldest first.
async fn path(h: &Harness, id: &str) -> Vec<Event> {
    let id = id.to_owned();
    h.db(move |db| store::events::path(db, &id).unwrap()).await
}

fn messages(path: &[Event]) -> Vec<Value> {
    build_model_messages(path, &ProjectionOptions::default()).unwrap()
}

async fn assets(h: &Harness, id: &str) -> Vec<nerve_contracts::Asset> {
    let id = id.to_owned();
    h.db(move |db| store::assets::list(db, &id).unwrap()).await
}

#[tokio::test]
async fn a_fork_copies_the_path_with_new_identities_and_files() {
    let f = fixture().await;
    let h = &f.h;
    let source_events = h.events("src").await;
    let source_assets = assets(h, "src").await;
    let source = h.engine.snapshot("src").await.unwrap();
    let snapshot = h.engine.fork("src", "evt_end").await.unwrap();
    let id = snapshot.conversation.id.clone();
    assert_eq!(snapshot.conversation.title, "F1: Plan");
    assert_eq!(snapshot.conversation.status, ConversationStatus::Idle);
    assert_eq!(snapshot.conversation.parent_conversation_id, None);
    assert!(snapshot.children.is_empty());
    assert_eq!(snapshot.config, {
        let mut config = source.config.clone();
        config.conversation_id = id.clone();
        config
    });

    let forked = path(h, &id).await;
    // user, assistant, read, sub, end and the notice; the side branch stays behind.
    assert_eq!(forked.len(), 6);
    let sequences: Vec<u64> = forked.iter().map(|event| event.sequence).collect();
    assert_eq!(sequences, [1, 2, 3, 4, 5, 6]);
    assert_eq!(h.events(&id).await.len(), 6);
    for event in &forked {
        assert!(event.id.starts_with("evt_") && event.id != "evt_side");
        assert_eq!(event.input_id, None);
    }
    assert_eq!(
        snapshot.conversation.head_event_id.as_ref(),
        Some(&forked[5].id)
    );
    assert_eq!(snapshot.conversation.last_user_message_at, None);
    assert!(snapshot.conversation.created_at.as_str() > AT);

    let normalize = |messages: &[Value]| {
        serde_json::to_string(messages)
            .unwrap()
            .replace("conversations/src/", "conversations/FORK/")
            .replace(&format!("conversations/{id}/"), "conversations/FORK/")
            .replace("conversations/kid/reports/", "conversations/FORK/reports/")
    };
    let copied = messages(&forked);
    let (notice_message, before) = copied.split_last().unwrap();
    let end = h
        .db(|db| store::events::path_to(db, "src", "evt_end").unwrap())
        .await;
    assert_eq!(normalize(before), normalize(&messages(&end)));

    let notice = &forked[5];
    assert_eq!(notice.kind, Kind::SystemEvent);
    assert_eq!(
        notice.payload,
        json!({
            "subtype": "fork",
            "sourceConversationId": "src",
            "sourceTitle": "Plan",
            "subagents": ["explore-auth"],
            "text": "Forked from conversation src. Sub-agents from before this point (explore-auth) are not available in this conversation. Using one of those names starts a new agent without its earlier context.",
        })
    );
    assert!(notice_message.to_string().contains("not a user request"));

    let copies = assets(h, &id).await;
    let asset = &copies[0];
    assert_ne!(asset.id, f.result_asset);
    assert_eq!(
        asset.logical_path,
        format!("conversations/{id}/tool-calls/tool1/result.json")
    );
    let read = forked
        .iter()
        .find(|event| event.kind == Kind::ToolCallResponse)
        .unwrap();
    assert_eq!(read.payload["assetIds"][0], asset.id.as_str());
    let bytes = h.engine.read_asset(&asset.id).await.unwrap();
    assert_eq!(bytes, br#"{"ok":true}"#);
    for (file, content) in [
        ("tool-calls/tool1/files/out.txt", "artifact"),
        ("quick-script/notes.txt", "scratch"),
        ("reports/exec1.md", "full report"),
    ] {
        let copy = h.data_dir.join(format!("conversations/{id}/{file}"));
        assert_eq!(std::fs::read_to_string(copy).unwrap(), content, "{file}");
    }
    let report = format!("conversations/{id}/reports/exec1.md");
    assert!(forked[3].payload.to_string().contains(&report));

    assert_eq!(h.events("src").await, source_events);
    assert_eq!(assets(h, "src").await, source_assets);
    let after = h.engine.snapshot("src").await.unwrap();
    assert_eq!(
        after.conversation.head_event_id.as_deref(),
        Some("evt_side")
    );
    assert_eq!(
        h.fakes.knobs().copied_configurations,
        [("src".to_owned(), id.clone())]
    );

    let again = h.engine.fork(&id, &forked[5].id).await.unwrap();
    assert_eq!(again.conversation.title, "F2: Plan");
}

#[tokio::test]
async fn unfinished_work_sub_agents_and_foreign_events_cannot_be_forked() {
    let f = fixture().await;
    let h = &f.h;
    let refused = |source: &'static str, event: &'static str| async move {
        h.engine.fork(source, event).await.unwrap_err().message
    };
    assert!(refused("kid", "evt_end").await.contains("Sub-agent"));
    assert!(refused("kid", "evt_missing").await.contains("Sub-agent"));
    assert!(
        refused("src", "evt_missing")
            .await
            .contains("another conversation")
    );
    h.insert_command("src", "bash", "x").await;
    assert!(refused("src", "evt_end").await.contains("unfinished"));
}

async fn folders(h: &Harness) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(h.data_dir.join("conversations"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn a_failed_fork_leaves_no_rows_and_no_directory() {
    let f = fixture().await;
    let h = &f.h;
    let count = || h.db(|db| store::conversations::identities(db).unwrap().len());
    let before = count().await;
    h.engine
        .unit(|unit| {
            unit.db.execute_batch(
                "CREATE TRIGGER boom BEFORE INSERT ON asset \
                 BEGIN SELECT RAISE(ABORT, 'boom'); END",
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let error = h.engine.fork("src", "evt_end").await.unwrap_err();
    assert!(error.message.contains("boom"), "{}", error.message);
    assert_eq!(count().await, before);
    assert_eq!(folders(h).await, ["kid", "src"]);
    assert_eq!(h.events("src").await.len(), 6);
}

#[tokio::test]
async fn startup_removes_only_well_formed_directories_without_a_row() {
    let mut h = Harness::new().await;
    let kept = "conv_01M6VKMDHZMJ7ST028DS44PNCQ";
    let orphan = "conv_01M6VKMDHZMJ7ST028DS44PNCR";
    let other = "01M2052ZRJ4SCC04VYXTGM02AV";
    h.engine
        .create_conversation(CreateConversation {
            id: Some(kept.into()),
            project_id: h.project_id.clone(),
            ..CreateConversation::default()
        })
        .await
        .unwrap();
    for name in [kept, orphan, other, "notes"] {
        write(&h, &format!("conversations/{name}/file"), "x");
    }
    h.restart().await;
    let exists = |name: &str| h.data_dir.join("conversations").join(name).exists();
    assert!(!exists(orphan));
    for name in [kept, other, "notes"] {
        assert!(exists(name), "{name}");
    }
}

#[tokio::test]
async fn a_fork_from_inside_a_finished_execution_stays_idle_after_a_restart() {
    let mut h = Harness::new().await;
    let id = h.conversation().await;
    h.respond(text("answer"));
    h.prompt(&id, "input_source", "Question").await;
    h.until(&id, |s| {
        s.last_sequence >= 4 && s.conversation.status == ConversationStatus::Idle
    })
    .await;
    let point = h
        .events(&id)
        .await
        .into_iter()
        .find(|event| event.kind == Kind::AssistantMessage)
        .unwrap();
    let fork = h.engine.fork(&id, &point.id).await.unwrap().conversation.id;
    let history = |h: &Harness| {
        let engine = h.engine.clone();
        let fork = fork.clone();
        async move {
            let page = HistoryPage {
                limit: Some(100),
                ..HistoryPage::default()
            };
            let mut events = engine.history_page(&fork, page).await.unwrap();
            events.reverse();
            messages(&events)
        }
    };
    let copied = history(&h).await;
    h.restart().await;
    let snapshot = h.engine.snapshot(&fork).await.unwrap();
    assert_eq!(snapshot.conversation.status, ConversationStatus::Idle);
    assert_eq!(history(&h).await, copied);
}
