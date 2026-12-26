use super::*;
use serde_json::json;

fn activity(id: &str, status: &str, extra: serde_json::Value) -> Activity {
    let mut base = json!({
        "id": id, "kind": "git.push", "title": format!("Title {id}"), "status": status,
        "revision": 1, "actions": {"cancel": false, "retry": false},
        "startedAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:10.000Z",
    });
    base.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(base).expect("activity")
}

fn conversation(id: &str, status: &str, extra: serde_json::Value) -> ConversationSummary {
    let mut base = json!({
        "id": id, "projectId": "proj_1", "title": format!("Chat {id}"), "status": status,
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:01:00.000Z",
        "childCount": 0, "paused": false, "pendingWork": false, "references": [],
        "pendingInput": null, "completedAt": null, "pinnedAt": null,
        "statusClearedAt": null, "lastUserMessageAt": null, "lastParentPromptAt": null,
        "parentConversationId": null, "parentToolCallId": null,
    });
    base.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(base).expect("summary")
}

fn items(
    activities: &[Activity],
    conversations: &[ConversationSummary],
    read: &[&str],
) -> Vec<NotificationItem> {
    let refs: Vec<_> = conversations.iter().collect();
    let names = HashMap::from([("proj_2".to_string(), "Other".to_string())]);
    let read: HashSet<String> = read.iter().map(|s| s.to_string()).collect();
    build(&Input {
        activities,
        conversations: &refs,
        project_names: &names,
        active_project_id: Some("proj_1"),
        read_ids: &read,
        unseen: &HashSet::new(),
    })
}

#[test]
fn ranks_attention_then_running_then_finished_newest_first() {
    let activities = [
        activity(
            "old",
            "succeeded",
            json!({"finishedAt": "2026-01-01T00:00:20.000Z"}),
        ),
        activity(
            "new",
            "failed",
            json!({"finishedAt": "2026-01-01T00:00:50.000Z"}),
        ),
        activity("run", "running", json!({})),
    ];
    let waiting = conversation("c1", "waiting", json!({}));
    let list = items(&activities, &[waiting], &[]);
    let ids: Vec<_> = list.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["attention:c1", "run", "new", "old"]);
}

#[test]
fn notices_and_settings_failures_list_under_attention() {
    let activities = [
        activity("run", "running", json!({})),
        activity("note", "succeeded", json!({"notice": true})),
    ];
    let list = items(&activities, &[], &[]);
    assert_eq!(list[0].id, "note");
    assert_eq!(list[0].rank(), 0);
}

#[test]
fn children_group_under_their_parent() {
    let activities = [
        activity("parent", "running", json!({})),
        activity("a", "succeeded", json!({"parentId": "parent"})),
        activity("b", "running", json!({"parentId": "parent"})),
        activity("orphan", "running", json!({"parentId": "gone"})),
    ];
    let list = items(&activities, &[], &[]);
    // The orphan has a parent id, so it never lists at the top level either.
    assert_eq!(list.len(), 1);
    let parent = &list[0];
    assert_eq!(parent.children.len(), 2);
    assert_eq!(parent.children[0].status, ChildStatus::Done);
    assert_eq!(parent.progress, Some((1.0, 2.0)));
    assert_eq!(parent.context, "1 of 2");
}

#[test]
fn conversations_needing_the_user_become_items() {
    let pending = json!({"pendingInput": {
        "conversationId": "c1", "conversationTitle": "Chat c1",
        "kind": "approval", "toolCallId": "t1",
    }});
    let conversations = [
        conversation("c1", "waiting", pending),
        conversation("c2", "failed", json!({"projectId": "proj_2"})),
        conversation(
            "c3",
            "idle",
            json!({"pendingWork": false, "status": "interrupted"}),
        ),
        conversation("c4", "running", json!({})),
        conversation("c5", "idle", json!({})),
    ];
    let list = items(&[], &conversations, &["failed:c2"]);
    let by_id = |id: &str| list.iter().find(|i| i.id == id).expect(id);
    assert_eq!(list.len(), 3);
    let c1 = by_id("attention:c1");
    assert_eq!(c1.title, "Approval needed");
    assert_eq!(c1.source, Source::Approval);
    assert_eq!(c1.context, "Chat c1");
    assert_eq!(c1.action, Some(Action::Open));
    assert!(c1.unread);
    let c2 = by_id("failed:c2");
    assert_eq!(c2.title, "Agent failed");
    assert_eq!(c2.context, "Other · Chat c2");
    assert!(!c2.unread);
    assert_eq!(by_id("failed:c3").title, "Agent interrupted");
}

#[test]
fn activity_context_and_actions() {
    let activities = [activity(
        "push",
        "failed",
        json!({
            "title": "Push api", "actions": {"cancel": false, "retry": true},
            "scope": {"projectId": "proj_2", "projectName": "Other", "repositoryPath": "/src/api"},
            "error": {"message": "rejected"},
        }),
    )];
    let item = &items(&activities, &[], &[])[0];
    // "api" is already in the title.
    assert_eq!(item.context, "Other");
    assert_eq!(item.detail.as_deref(), Some("rejected"));
    assert_eq!(item.action, Some(Action::Retry));
    assert_eq!(item.kind, Kind::Failed);
    assert!(item.unread);
}

#[test]
fn time_is_elapsed_while_running_and_age_after() {
    let mut item = items(&[activity("a", "running", json!({}))], &[], &[]).remove(0);
    let start = item.at_ms;
    assert_eq!(notification_time(&item, start + 75_000), "1m 15s");
    item.kind = Kind::Succeeded;
    assert_eq!(notification_time(&item, start + 30_000), "now");
    assert_eq!(notification_time(&item, start + 600_000), "10m");
    assert_eq!(notification_time(&item, start + 7_200_000), "2h");
    assert_eq!(notification_time(&item, start + 3 * 86_400_000), "3d");
}

#[test]
fn a_local_notice_becomes_an_unread_item_by_level() {
    let notice = |level| LocalNotice {
        level,
        title: "Fetch failed".into(),
        detail: String::new(),
    };
    let error = notice(Level::Error).item(3, 100, true);
    assert_eq!(
        (error.id.as_str(), error.kind, error.unread),
        ("local:3", Kind::Failed, true)
    );
    assert_eq!(error.detail, None);
    let warning = notice(Level::Warning).item(4, 100, false);
    assert_eq!(warning.kind, Kind::Attention);
    // It lists under "Needs attention", and only the user can remove it.
    assert!(warning.is_dismissible());
    let mut with_detail = notice(Level::Info);
    with_detail.detail = "why".into();
    assert_eq!(with_detail.item(5, 1, false).detail.as_deref(), Some("why"));
}

#[test]
fn a_repeated_local_notice_is_found_not_stacked() {
    let notice = |detail: &str| LocalNotice {
        level: Level::Error,
        title: "Could not read changes".into(),
        detail: detail.into(),
    };
    let held = vec![(1, notice("a"), 10), (2, notice("b"), 20)];
    assert_eq!(duplicate_of(&held, &notice("b")), Some(1));
    assert_eq!(duplicate_of(&held, &notice("c")), None);
}

#[test]
fn settled_work_folds_to_one_line_and_settings_links_offer_them() {
    let activities = [
        activity("done", "succeeded", json!({})),
        activity("off", "failed", json!({"settingsPage": "providers"})),
    ];
    let items = items(&activities, &[], &[]);
    let done = items.iter().find(|i| i.id == "done").unwrap();
    assert!(done.is_compact());
    let off = items.iter().find(|i| i.id == "off").unwrap();
    assert_eq!(off.action, Some(Action::Settings));
    assert_eq!(off.rank(), 0);
}

#[test]
fn unreadable_conversations_group_by_project_and_share_their_error() {
    let entry = |id: &str, project: &str, error: &str| json!({"id": id, "projectId": project, "projectName": project, "title": id, "error": error});
    let activities = [activity(
        "u",
        "failed",
        json!({"unreadableConversations": [
            entry("a", "one", "bad"), entry("b", "two", "bad"), entry("c", "three", "bad"),
        ]}),
    )];
    let items = items(&activities, &[], &[]);
    assert_eq!(items[0].source, Source::Conversations);
    assert_eq!(items[0].context, "one, two +1 more");
    assert_eq!(items[0].detail.as_deref(), Some("bad"));
    assert_eq!(items[0].rank(), 0);
}
