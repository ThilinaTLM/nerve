use std::rc::Rc;

use serde_json::{Map, json};

use super::*;
use crate::transcript::rows::{FoldSummary, LiveOutput, QueuedState, ToolKey};

fn entry(id: &str, previous: Option<&str>) -> Anchor {
    Anchor {
        event_id: id.into(),
        previous_event_id: previous.map(Into::into),
    }
}

fn user_target() -> Target {
    Target::Message {
        text: "Hello".into(),
        entry: Some(entry("e1", Some("e0"))),
        user: true,
    }
}

fn idle() -> MenuContext {
    MenuContext {
        rewind_locked: false,
        branching: true,
        ..MenuContext::default()
    }
}

fn find<'a>(lines: &'a [MenuLine], label: &str) -> Option<&'a MenuItem> {
    lines.iter().find_map(|line| match line {
        MenuLine::Item(item) if item.label == label => Some(item),
        _ => None,
    })
}

fn labels(lines: &[MenuLine]) -> Vec<&str> {
    lines
        .iter()
        .map(|line| match line {
            MenuLine::Item(item) => item.label,
            MenuLine::Separator => "---",
        })
        .collect()
}

#[test]
fn offers_rewind_and_edit_when_the_conversation_is_idle() {
    let lines = menu_model(&user_target(), idle());
    assert_eq!(
        labels(&lines),
        [
            "Copy content",
            "Quote",
            "---",
            "Edit message",
            "Rewind to here",
            "Fork from here",
            "---",
            "Copy ID",
        ]
    );
    assert!(lines.iter().all(|line| match line {
        MenuLine::Item(item) => !item.disabled,
        MenuLine::Separator => true,
    }));
    assert_eq!(
        find(&lines, "Edit message").map(|i| &i.action),
        Some(&MenuAction::EditMessage {
            event_id: "e1".into(),
            previous_event_id: Some("e0".into()),
            text: "Hello".into(),
        })
    );
    assert_eq!(
        find(&lines, "Quote").map(|i| &i.action),
        Some(&MenuAction::Quote("> Hello".into()))
    );
}

#[test]
fn disables_rewind_and_edit_while_work_is_running() {
    let lines = menu_model(
        &user_target(),
        MenuContext {
            rewind_locked: true,
            branching: true,
            ..MenuContext::default()
        },
    );
    for label in ["Rewind to here", "Fork from here", "Edit message"] {
        assert!(find(&lines, label).expect(label).disabled, "{label}");
    }
    assert!(!find(&lines, "Copy content").unwrap().disabled);
}

#[test]
fn omits_rewind_and_edit_for_a_read_only_conversation() {
    let lines = menu_model(&user_target(), MenuContext::default());
    for label in ["Rewind to here", "Fork from here", "Edit message"] {
        assert!(find(&lines, label).is_none(), "{label}");
    }
    assert!(find(&lines, "Copy ID").is_some());
}

#[test]
fn a_sub_agents_prompts_cannot_be_edited() {
    let ctx = MenuContext {
        sub_agent: true,
        ..idle()
    };
    let lines = menu_model(&user_target(), ctx);
    assert!(find(&lines, "Edit message").is_none());
    assert!(find(&lines, "Fork from here").is_some());
}

#[test]
fn a_streaming_reply_has_nothing_stored_to_act_on() {
    let lines = menu_model(
        &Target::Message {
            text: "Hi".into(),
            entry: None,
            user: false,
        },
        idle(),
    );
    assert_eq!(labels(&lines), ["Copy content", "Quote"]);
}

#[test]
fn assistant_messages_cannot_be_edited() {
    let lines = menu_model(
        &Target::Message {
            text: "Hi".into(),
            entry: Some(entry("e2", Some("e1"))),
            user: false,
        },
        idle(),
    );
    assert!(find(&lines, "Edit message").is_none());
    assert_eq!(
        find(&lines, "Rewind to here").map(|i| &i.action),
        Some(&MenuAction::Rewind("e2".into()))
    );
}

fn tool(id: &str, name: &str, status: ToolStatus) -> ToolRow {
    ToolRow {
        key: ToolKey::Provider(format!("call_{id}")),
        record_id: Some(format!("tool_{id}")),
        name: name.into(),
        arguments: Map::new(),
        partial_args: None,
        status,
        args_preview: json!({ "path": format!("{id}.ts") }),
        result_preview: json!("ok"),
        overflow: None,
        live_output: LiveOutput::default(),
        interaction: None,
        outcome_unknown: false,
        supervising: false,
        supervision: None,
        started_at: None,
        finished_at: None,
    }
}

fn tool_row(tool: ToolRow) -> Rc<Row> {
    Rc::new(Row {
        key: RowKey::Tool(tool.key.clone()),
        version: 1,
        kind: RowKind::Tool(Box::new(tool)),
    })
}

fn anchors(key: &RowKey) -> Option<Anchor> {
    match key {
        RowKey::Tool(ToolKey::Provider(id)) => Some(entry(&format!("resp_{id}"), None)),
        _ => None,
    }
}

#[test]
fn a_tool_group_copies_every_call_toggles_and_rewinds_to_its_last_call() {
    let fold = Row {
        key: RowKey::Activity,
        version: 1,
        kind: RowKind::Fold(FoldSummary {
            members: vec![
                tool_row(tool("a", "read", ToolStatus::Completed)),
                tool_row(tool("b", "bash", ToolStatus::Completed)),
            ],
        }),
    };
    let target = target_for(&fold, &anchors, false).expect("menu");
    let lines = menu_model(&target, idle());
    let Some(MenuItem {
        action: MenuAction::CopyContent(content),
        ..
    }) = find(&lines, "Copy content")
    else {
        panic!("no Copy content");
    };
    assert!(content.starts_with("read\n"), "{content}");
    assert!(content.contains("\n\nbash\n"), "{content}");
    assert_eq!(
        find(&lines, "Expand group").map(|i| &i.action),
        Some(&MenuAction::ToggleGroup)
    );
    assert_eq!(
        find(&lines, "Rewind to here").map(|i| &i.action),
        Some(&MenuAction::Rewind("resp_call_b".into()))
    );
    assert!(find(&lines, "Copy ID").is_none());

    let open = target_for(&fold, &anchors, true).expect("menu");
    assert!(find(&menu_model(&open, idle()), "Collapse group").is_some());
}

#[test]
fn a_drafting_call_keeps_a_menu_with_nothing_settled_to_act_on() {
    let row = tool_row(tool("a", "bash", ToolStatus::Drafting));
    let target = target_for(&row, &anchors, false).expect("menu");
    assert_eq!(target, Target::ToolDraft);
    let lines = menu_model(&target, idle());
    assert_eq!(labels(&lines), ["Copy content"]);
    assert!(find(&lines, "Copy content").unwrap().disabled);
}

#[test]
fn a_tool_copies_its_call_and_id_and_rewinds_to_its_response() {
    let mut failed = tool("a", "bash", ToolStatus::Failed);
    failed.result_preview = json!({ "content": "exit 1" });
    let row = tool_row(failed);
    let lines = menu_model(&target_for(&row, &anchors, false).unwrap(), idle());
    assert_eq!(
        find(&lines, "Copy content").map(|i| &i.action),
        Some(&MenuAction::CopyContent(
            "bash\nArguments:\n{\n  \"path\": \"a.ts\"\n}\nResult:\n{\n  \"content\": \"exit 1\"\n}\nError:\nexit 1"
                .into()
        ))
    );
    assert_eq!(
        find(&lines, "Copy ID").map(|i| &i.action),
        Some(&MenuAction::CopyId("tool_a".into()))
    );
    assert_eq!(
        find(&lines, "Fork from here").map(|i| &i.action),
        Some(&MenuAction::Fork("resp_call_a".into()))
    );
}

#[test]
fn a_queued_prompt_offers_its_queue_actions() {
    let row = Row {
        key: RowKey::Queued {
            input_id: "input_1".into(),
        },
        version: 1,
        kind: RowKind::User {
            text: "Later".into(),
            queued: Some(QueuedState {
                input_id: "input_1".into(),
                waiting: true,
            }),
            event_id: None,
        },
    };
    let lines = menu_model(&target_for(&row, &anchors, false).unwrap(), idle());
    assert_eq!(
        labels(&lines),
        [
            "Copy content",
            "---",
            "Force push all queued prompts",
            "Edit prompt",
            "Discard",
            "---",
            "Copy ID",
        ]
    );
    assert!(find(&lines, "Discard").unwrap().destructive);
}

#[test]
fn thinking_copies_every_part() {
    let row = Row {
        key: RowKey::Block {
            turn_id: "t".into(),
            index: 0,
        },
        version: 1,
        kind: RowKind::ThinkingGroup {
            parts: vec!["one".into(), "two".into()],
            streaming: false,
            redacted: false,
        },
    };
    let target = target_for(&row, &|_| Some(entry("e3", None)), false).unwrap();
    assert_eq!(
        target,
        Target::Thinking {
            text: "one\n\ntwo".into(),
            entry: Some(entry("e3", None)),
        }
    );
    assert!(find(&menu_model(&target, idle()), "Edit message").is_none());
}

#[test]
fn a_blank_tool_error_has_nothing_to_copy() {
    let row = Row {
        key: RowKey::Activity,
        version: 1,
        kind: RowKind::ToolError(String::new()),
    };
    let lines = menu_model(&target_for(&row, &anchors, false).unwrap(), idle());
    assert_eq!(labels(&lines), ["Copy content"]);
    assert!(find(&lines, "Copy content").unwrap().disabled);
}

#[test]
fn a_selection_adds_copy_and_quote_in_front() {
    let lines = with_selection(
        menu_model(&user_target(), idle()),
        Some("part of it\nsecond line".into()),
        false,
    );
    assert_eq!(
        &labels(&lines)[..5],
        [
            "Copy selection",
            "Quote selection",
            "Quote and dictate",
            "---",
            "Copy content"
        ]
    );
    assert_eq!(
        find(&lines, "Quote selection").unwrap().action,
        MenuAction::Quote("> part of it\n> second line".into())
    );
    assert_eq!(
        find(&lines, "Copy selection").unwrap().action,
        MenuAction::CopyContent("part of it\nsecond line".into())
    );
}

#[test]
fn no_selection_leaves_the_menu_as_it_is() {
    let lines = menu_model(&user_target(), idle());
    assert_eq!(with_selection(lines.clone(), None, true), lines);
    assert_eq!(
        with_selection(lines.clone(), Some("  \n".into()), true),
        lines
    );
}

#[test]
fn a_stored_reply_can_be_read_aloud() {
    let reply = |entry| Target::Message {
        text: "Hello.".into(),
        entry,
        user: false,
    };
    let entry = Some(Anchor {
        event_id: "e1".into(),
        previous_event_id: None,
    });
    let offered = |target: &Target, read_aloud| {
        let ctx = MenuContext {
            read_aloud,
            at: Some(3),
            ..idle()
        };
        let lines = menu_model(target, ctx);
        (
            find(&lines, "Read aloud").is_some(),
            find(&lines, "Stop reading").is_some(),
            find(&lines, "Read from here").is_some(),
        )
    };
    let stored = reply(entry);
    assert_eq!(offered(&stored, ReadAloud::Read), (true, false, true));
    assert_eq!(offered(&stored, ReadAloud::Stop), (false, true, true));
    assert_eq!(offered(&stored, ReadAloud::Hidden), (false, false, false));
    assert_eq!(
        offered(&reply(None), ReadAloud::Read),
        (false, false, false)
    );
    assert_eq!(
        offered(&user_target(), ReadAloud::Read),
        (false, false, false)
    );
}

#[test]
fn a_scheduled_compaction_offers_only_its_cancellation() {
    let row = |status: &str| {
        let operation = serde_json::from_value(json!({
            "id": "evt_9", "attempt": 1, "headEventId": null, "reason": "manual", "revision": 1,
            "startedAt": "2027-01-02T10:00:00.000Z", "status": status, "summaryPreview": "",
        }))
        .unwrap();
        Row {
            key: RowKey::Queued {
                input_id: "evt_9".into(),
            },
            version: 1,
            kind: RowKind::Compaction(
                crate::transcript::notice::compaction_operation(&operation, true).unwrap(),
            ),
        }
    };
    let menu = |status| menu_model(&target_for(&row(status), &anchors, false).unwrap(), idle());
    let scheduled = menu("queued");
    assert_eq!(labels(&scheduled), ["Cancel scheduled compaction"]);
    assert_eq!(
        find(&scheduled, "Cancel scheduled compaction").map(|i| &i.action),
        Some(&MenuAction::CancelCompaction)
    );
    // The server can only cancel it until it starts.
    assert!(find(&menu("running"), "Cancel scheduled compaction").is_none());
}
