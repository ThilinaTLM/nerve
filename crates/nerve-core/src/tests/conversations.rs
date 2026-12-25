//! `ai-title-race`, `project.service`, `conversation-delete`, `conversation-assets`,
//! `asset-store` and `configuration-creation`.

use super::fakes::{Harness, eventually, tool_call};
use crate::assets::NewAsset;
use crate::ports::CreateConversation;
use crate::{Error, ErrorKind};
use nerve_contracts::{AssetCategory, ConversationStatus, ConversationUpdateParamsPatch};
use serde_json::json;
use std::time::Duration;

// Titles

struct Titled {
    h: Harness,
    id: String,
}

async fn titled(create: impl FnOnce(&mut CreateConversation)) -> Titled {
    let h = Harness::new().await;
    *h.fakes.title.lock().unwrap() = Some("configured".into());
    h.fakes.knobs().hold_titles = true;
    let mut input = CreateConversation {
        project_id: h.project_id.clone(),
        ..CreateConversation::default()
    };
    create(&mut input);
    let id = h
        .engine
        .create_conversation(input)
        .await
        .unwrap()
        .conversation
        .id;
    Titled { h, id }
}

impl Titled {
    /// Delivers a first prompt whose run stays open.
    async fn prompted(&self, prompt: &str) {
        self.h.prompt(&self.id, "first", prompt).await;
        eventually!(!self.h.payloads(&self.id, "user_message").await.is_empty());
        settle().await;
    }

    fn requests(&self) -> usize {
        self.h.fakes.knobs().title_requests.len()
    }

    async fn title(&self) -> String {
        let snapshot = self.h.engine.snapshot(&self.id).await.unwrap();
        snapshot.conversation.title
    }

    async fn answer(&self, index: usize, title: &str) {
        let sender = self.h.fakes.held_titles.lock().unwrap().remove(index);
        let _ = sender.send(title.to_owned());
        settle().await;
    }

    async fn rename(&self, title: &str) {
        let patch: ConversationUpdateParamsPatch =
            serde_json::from_value(json!({ "title": title })).unwrap();
        self.h
            .engine
            .update_conversation(&self.id, patch)
            .await
            .unwrap();
    }
}

/// Lets background work that nothing reports finish.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(30)).await;
}

const PROMPT: &str = "Fix the settings focus regression";

#[tokio::test]
async fn one_request_for_a_new_root_changes_only_the_title() {
    let t = titled(|_| {}).await;
    t.prompted(PROMPT).await;
    t.h.prompt(&t.id, "second", "and the tab order").await;
    settle().await;
    assert_eq!(t.requests(), 1);
    let row = || {
        let id = t.id.clone();
        t.h.db(move |db| crate::store::conversations::require(db, &id).unwrap())
    };
    let mut before = row().await;
    t.answer(0, "Fix settings keyboard focus regression").await;
    before.title = "Fix settings keyboard focus regression".into();
    assert_eq!(row().await, before);
}

#[tokio::test]
async fn a_rename_delete_or_settings_change_wins_over_the_answer() {
    for scenario in ["rename", "same rename", "delete", "disable", "model change"] {
        let t = titled(|_| {}).await;
        t.prompted(PROMPT).await;
        match scenario {
            "rename" => t.rename("My title").await,
            "same rename" => {
                let current = t.title().await;
                t.rename(&current).await;
            }
            "delete" => t.h.engine.delete_conversation(&t.id).await.unwrap(),
            "disable" => *t.h.fakes.title.lock().unwrap() = None,
            _ => t.h.fakes.knobs().title_model = Some("other".into()),
        }
        let deleted = scenario == "delete";
        let before = if deleted {
            String::new()
        } else {
            t.title().await
        };
        t.answer(0, "Background title must not win").await;
        if deleted {
            assert!(t.h.engine.snapshot(&t.id).await.is_err());
        } else {
            assert_eq!(t.title().await, before, "{scenario}");
        }
    }
}

#[tokio::test]
async fn only_the_placeholder_title_at_creation_allows_an_ai_title() {
    let placeholder = titled(|input| input.title = Some("New Conversation".into())).await;
    placeholder.prompted(PROMPT).await;
    assert_eq!(placeholder.requests(), 1);
    let explicit = titled(|input| input.title = Some("Release notes".into())).await;
    explicit.prompted(PROMPT).await;
    assert_eq!(explicit.requests(), 0);
    assert_eq!(explicit.title().await, "Release notes");
}

#[tokio::test]
async fn disabled_titles_children_and_meaningless_prompts_ask_no_model() {
    let disabled = titled(|_| {}).await;
    *disabled.h.fakes.title.lock().unwrap() = None;
    disabled.prompted(PROMPT).await;
    assert_eq!(disabled.requests(), 0);
    for prompt in ["hello", "@/a.png"] {
        let t = titled(|_| {}).await;
        t.prompted(prompt).await;
        assert_eq!(t.requests(), 0, "{prompt}");
    }
    let t = titled(|_| {}).await;
    let child = t.h.child(&t.id).await;
    let input = serde_json::from_value(json!({
        "conversationId": child, "inputId": "assignment", "text": PROMPT,
        "source": "parent_conversation", "senderConversationId": t.id,
    }))
    .unwrap();
    t.h.engine.submit_input(input).await.unwrap();
    eventually!(!t.h.payloads(&child, "user_message").await.is_empty());
    settle().await;
    assert_eq!(t.requests(), 0);
}

#[tokio::test]
async fn naming_before_the_first_prompt_prevents_generation() {
    let t = titled(|_| {}).await;
    t.rename("New Conversation").await;
    t.prompted(PROMPT).await;
    assert_eq!(t.requests(), 0);
}

#[tokio::test]
async fn conversations_from_before_a_restart_are_not_candidates() {
    let mut t = titled(|_| {}).await;
    t.h.restart().await;
    t.prompted(PROMPT).await;
    assert_eq!(t.requests(), 0);
}

#[tokio::test]
async fn an_older_answer_cannot_overwrite_a_newer_one() {
    let t = titled(|input| input.id = Some("conv_reused".into())).await;
    t.prompted(PROMPT).await;
    t.h.engine.delete_conversation(&t.id).await.unwrap();
    t.h.engine
        .create_conversation(CreateConversation {
            id: Some(t.id.clone()),
            project_id: t.h.project_id.clone(),
            ..CreateConversation::default()
        })
        .await
        .unwrap();
    t.h.prompt(&t.id, "again", PROMPT).await;
    eventually!(t.requests() == 2);
    t.answer(1, "Fix newer settings focus regression").await;
    t.answer(0, "Fix older settings focus regression").await;
    assert_eq!(t.title().await, "Fix newer settings focus regression");
}

// Projects

async fn project_exists(h: &Harness) -> bool {
    let projects = h.engine.list_projects().await.unwrap();
    projects.iter().any(|project| project.id == h.project_id)
}

async fn forbid(h: &Harness, trigger: &'static str) {
    h.engine
        .unit(move |unit| Ok(unit.db.execute_batch(trigger)?))
        .await
        .unwrap();
}

#[tokio::test]
async fn project_deletion_awaits_its_cleanup_once_after_removal() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    h.fakes.knobs().hold_cleanup = true;
    let engine = h.engine.clone();
    let project = h.project_id.clone();
    let deletion = tokio::spawn(async move { engine.delete_project(&project).await });
    eventually!(!h.fakes.knobs().deleted_projects.is_empty());
    assert!(!project_exists(&h).await);
    assert_eq!(h.fakes.knobs().deleted_conversations, [id]);
    assert!(!deletion.is_finished());
    h.fakes.finish_executions();
    deletion.await.unwrap().unwrap();
    assert_eq!(
        h.fakes.knobs().deleted_projects,
        std::slice::from_ref(&h.project_id)
    );
}

#[tokio::test]
async fn a_failed_removal_keeps_the_project_and_calls_no_cleanup() {
    for trigger in [
        "CREATE TRIGGER keep BEFORE DELETE ON conversation \
         BEGIN SELECT RAISE(ABORT, 'conversation deletion failed'); END",
        "CREATE TRIGGER keep BEFORE DELETE ON project \
         BEGIN SELECT RAISE(ABORT, 'project removal failed'); END",
    ] {
        let h = Harness::new().await;
        h.conversation().await;
        forbid(&h, trigger).await;
        let error = h.engine.delete_project(&h.project_id).await.unwrap_err();
        assert!(error.message.contains("failed"), "{}", error.message);
        assert!(project_exists(&h).await);
        assert!(h.fakes.knobs().deleted_projects.is_empty());
    }
}

// Deletion

#[tokio::test]
async fn deleting_a_damaged_conversation_removes_descendants_work_and_files() {
    for damage in [
        "UPDATE conversation SET status='broken' WHERE id IN ('{bad}','{child}')",
        "UPDATE conversation_event SET payload='{' WHERE conversation_id='{bad}'",
    ] {
        let h = Harness::new().await;
        let bad = h.conversation().await;
        let healthy = h.conversation().await;
        let child = h.child(&bad).await;
        let folder = |id: &str| h.data_dir.join("conversations").join(id);
        for id in [&bad, &child, &healthy] {
            std::fs::create_dir_all(folder(id).join("config")).unwrap();
            std::fs::write(folder(id).join("config/agent.json"), "{").unwrap();
        }
        h.insert_command(&child, "bash", "x").await;
        let damage = damage.replace("{bad}", &bad).replace("{child}", &child);
        let (first, second) = (bad.clone(), child.clone());
        h.engine
            .unit(move |unit| {
                crate::store::events::append(
                    unit.db,
                    crate::store::events::NewEvent {
                        id: "evt_bad".into(),
                        conversation_id: first,
                        previous_event_id: None,
                        kind: nerve_contracts::ConversationEventType::UserMessage,
                        llm_representation: nerve_contracts::LlmRepresentation::User,
                        turn_id: None,
                        input_id: None,
                        payload: json!({ "originalText": "probe" }),
                        created_at: "2026-10-10T00:00:00.000Z".into(),
                    },
                )?;
                unit.db.execute_batch(&format!(
                    "PRAGMA ignore_check_constraints=ON; \
                     INSERT INTO input_queue (input_id, conversation_id, acceptance_sequence, \
                       source, sender_conversation_id, content, delivery_target, \
                       target_execution_id, wake_when_idle, accepted_at) \
                     VALUES ('queued', '{second}', 1, 'user', NULL, '{{', 'next_turn', NULL, 1, \
                       '2026-10-10T00:00:00.000Z'); \
                     UPDATE tool_call SET arguments='{{'; {damage}; \
                     PRAGMA ignore_check_constraints=OFF"
                ))?;
                Ok(())
            })
            .await
            .unwrap();
        h.engine.delete_conversation(&bad).await.unwrap();
        h.engine.delete_conversation(&bad).await.unwrap();
        let gone = [bad.clone(), child.clone()];
        let (rows, work): (i64, i64) = h
            .db(move |db| {
                let count = |sql: &str| -> i64 {
                    db.query_row(sql, [&gone[0], &gone[1]], |row| row.get(0))
                        .unwrap()
                };
                (
                    count("SELECT count(*) FROM conversation WHERE id IN (?1, ?2)"),
                    count(
                        "SELECT (SELECT count(*) FROM input_queue WHERE conversation_id IN (?1, ?2)) \
                         + (SELECT count(*) FROM tool_call WHERE conversation_id IN (?1, ?2))",
                    ),
                )
            })
            .await;
        assert_eq!((rows, work), (0, 0));
        assert!(!folder(&bad).exists() && !folder(&child).exists());
        assert!(folder(&healthy).join("config/agent.json").exists());
        assert!(h.engine.snapshot(&healthy).await.is_ok());
    }
}

#[tokio::test]
async fn deletion_aborts_an_active_call_before_removing_its_files() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    h.fakes.knobs().hold = true;
    h.respond(tool_call("call", "echo", json!({ "text": "late result" })));
    h.prompt(&id, "input", "Use the tool").await;
    eventually!(h.fakes.dispatches() == 1);
    let key = id.clone();
    h.engine
        .unit(move |unit| {
            unit.db.execute_batch(&format!(
                "PRAGMA ignore_check_constraints=ON; \
                 UPDATE conversation SET status='broken' WHERE id='{key}'; \
                 PRAGMA ignore_check_constraints=OFF"
            ))?;
            Ok(())
        })
        .await
        .unwrap();
    // The held call only ends when its token is cancelled.
    tokio::time::timeout(Duration::from_secs(5), h.engine.delete_conversation(&id))
        .await
        .expect("deletion cancels the call")
        .unwrap();
    assert!(h.events(&id).await.is_empty());
    assert!(!h.data_dir.join("conversations").join(&id).exists());
}

// Assets

fn asset(conversation: &str, call: &str, category: AssetCategory, name: &str) -> NewAsset {
    NewAsset {
        conversation_id: conversation.into(),
        tool_call_id: Some(call.into()),
        async_bash_id: None,
        category,
        logical_path: format!("conversations/{conversation}/tool-calls/{call}/{name}"),
        media_type: Some("image/png".into()),
    }
}

#[tokio::test]
async fn a_missing_asset_differs_from_an_image_of_another_conversation() {
    let h = Harness::new().await;
    let one = h.conversation().await;
    let other = h.conversation().await;
    let image = h
        .engine
        .write_asset(
            asset(&other, "other_tool", AssetCategory::Image, "image.png"),
            vec![1],
        )
        .await
        .unwrap();
    let content = json!({
        "contentBlocks": [{ "type": "image", "assetId": image.id, "mimeType": "image/png" }],
    });
    let result = h
        .engine
        .write_asset(
            asset(&one, "tool", AssetCategory::Payload, "result.json"),
            content.to_string().into_bytes(),
        )
        .await
        .unwrap();
    let (key, asset_id) = (one.clone(), result.id.clone());
    h.engine
        .unit(move |unit| {
            unit.append_event(
                &key,
                nerve_contracts::ConversationEventType::ToolCallResponse,
                nerve_contracts::LlmRepresentation::User,
                None,
                None,
                json!({
                    "toolCallId": "tool", "providerCallId": null, "toolName": "read",
                    "arguments": {}, "origin": "user", "assistantEventId": null,
                    "contentIndex": null, "outcome": "completed", "agentProjection": [],
                    "userProjection": { "argsPreview": {}, "resultPreview": {} },
                    "supervision": null, "interactionResolution": null,
                    "resolutionRequestId": null, "assetIds": [asset_id],
                }),
            )
        })
        .await
        .unwrap();
    // The image belongs to another conversation, so it is not among this one's assets.
    let details = || h.engine.tool_call_details(&one, "tool");
    let missing = |error: Error| {
        assert_eq!(error.kind, ErrorKind::NotFound, "{}", error.message);
        assert_eq!(error.message, "Asset not found.");
    };
    missing(details().await.unwrap_err());
    let (image_id, owner) = (image.id.clone(), one.clone());
    h.engine
        .unit(move |unit| {
            unit.db.execute(
                "UPDATE asset SET conversation_id = ? WHERE id = ?",
                [&owner, &image_id],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let foreign = details().await.unwrap_err();
    assert_eq!(foreign.message, "Image asset does not belong to tool call");
    std::fs::remove_file(h.engine.asset_path(&result.logical_path).unwrap()).unwrap();
    missing(details().await.unwrap_err());
}

#[tokio::test]
async fn asset_reads_tell_a_missing_asset_apart() {
    let h = Harness::new().await;
    let id = h.conversation().await;
    let image = h
        .engine
        .write_asset(
            asset(&id, "tool_1", AssetCategory::Image, "image"),
            vec![1, 2, 3],
        )
        .await
        .unwrap();
    assert_eq!(h.engine.read_asset(&image.id).await.unwrap(), [1, 2, 3]);
    std::fs::remove_file(h.engine.asset_path(&image.logical_path).unwrap()).unwrap();
    for asset_id in [image.id.as_str(), "unknown"] {
        let error = h.engine.read_asset(asset_id).await.unwrap_err();
        assert_eq!(error.kind, ErrorKind::NotFound);
        assert_eq!(error.message, "Asset not found.");
    }
}

// Creation

#[tokio::test]
async fn creation_saves_configuration_before_it_accepts_work() {
    for fails in [false, true] {
        let h = Harness::new().await;
        {
            let mut knobs = h.fakes.knobs();
            knobs.hold_initialization = true;
            knobs.initialization_error = fails.then(|| "Persistence failed".into());
        }
        let engine = h.engine.clone();
        let input = CreateConversation {
            id: Some("new".into()),
            project_id: h.project_id.clone(),
            ..CreateConversation::default()
        };
        let creating = tokio::spawn(async move { engine.create_conversation(input).await });
        eventually!(!h.fakes.knobs().creations.is_empty());
        // The row exists before the configuration is written.
        let exists = || h.db(|db| crate::store::conversations::exists(db, "new").unwrap());
        assert!(exists().await);
        let early = serde_json::from_value(json!({
            "conversationId": "new", "inputId": "input", "source": "user", "text": "Too early",
        }))
        .unwrap();
        let error = h.engine.submit_input(early).await.unwrap_err();
        assert!(error.message.contains("still being initialized"));
        h.fakes.finish_executions();
        let created = creating.await.unwrap();
        if fails {
            assert!(created.unwrap_err().message.contains("Persistence failed"));
            assert!(!exists().await);
        } else {
            let snapshot = created.unwrap();
            assert_eq!(snapshot.conversation.id, "new");
            assert_eq!(snapshot.conversation.status, ConversationStatus::Idle);
        }
    }
}

#[tokio::test]
async fn a_creation_repeated_after_a_crash_initializes_once() {
    let mut h = Harness::new().await;
    h.fakes.knobs().hold_initialization = true;
    let input = CreateConversation {
        id: Some("new".into()),
        project_id: h.project_id.clone(),
        ..CreateConversation::default()
    };
    let (engine, first) = (h.engine.clone(), input.clone());
    let crashed = tokio::spawn(async move { engine.create_conversation(first).await });
    eventually!(!h.fakes.knobs().creations.is_empty());
    // The first creation is abandoned, as in a crash.
    crashed.abort();
    let _ = crashed.await;
    h.restart().await;
    {
        let mut knobs = h.fakes.knobs();
        knobs.hold_initialization = false;
        knobs.creations.clear();
    }
    h.engine.create_conversation(input.clone()).await.unwrap();
    assert_eq!(h.fakes.knobs().creations, ["new"]);
}
