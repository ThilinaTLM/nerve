use super::*;
use nerve_client::contracts::ConversationEventType::{self as Type, *};

/// (id, previous, type, text).
pub fn tree(events: &[(&str, &str, Type, &str)]) -> Branches {
    Branches::new(
        events
            .iter()
            .map(|(id, previous, type_, text)| EventTreeNode {
                id: (*id).into(),
                previous_event_id: (!previous.is_empty()).then(|| (*previous).into()),
                type_: *type_,
                text: (*text).into(),
                tool_calls: u64::from(*text == "tools"),
                created_at: "2026-10-10T00:00:00Z".into(),
            })
            .collect(),
    )
}

/// One question answered twice; the second branch has a follow-up.
fn forked() -> Branches {
    tree(&[
        ("s0", "", SystemEvent, ""),
        ("ask", "s0", UserMessage, "Ask"),
        ("a1", "ask", AssistantMessage, "tools"),
        ("r1", "a1", ToolCallResponse, ""),
        ("a2", "r1", AssistantMessage, "Answer"),
        ("done", "a2", SystemEvent, ""),
        // Sent after the run ended, and after a rewind to the answer.
        ("s1", "done", SystemEvent, ""),
        ("one", "s1", UserMessage, "One"),
        ("one-a", "one", AssistantMessage, "First"),
        ("s2", "a2", SystemEvent, ""),
        ("two", "s2", UserMessage, "Two"),
        ("two-a", "two", AssistantMessage, "Second"),
        ("two-done", "two-a", SystemEvent, ""),
        ("more", "two-done", UserMessage, "More"),
    ])
}

#[test]
fn a_message_and_its_run_are_one_card_and_forks_look_past_system_events() {
    let t = forked();
    let texts: Vec<_> = t.cards().iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["Ask", "One", "Two", "More"]);
    assert_eq!(t.cards()[0].reply.as_deref(), Some("Answer"));
    assert_eq!(t.cards()[0].tools, 1);
    assert_eq!(t.cards()[0].children, [1, 2]);
    assert_eq!(t.count(), 2);
    assert_eq!(
        (t.others("one"), t.others("two"), t.others("ask")),
        (1, 1, 0)
    );
    // Only the message itself has other versions, not its reply.
    assert_eq!(t.others("two-a"), 0);
}

#[test]
fn actions_land_on_the_reply_the_branch_end_and_the_event_before() {
    let t = forked();
    assert_eq!(t.end(0), Some("a2"));
    assert_eq!(t.end(3), None);
    assert_eq!(t.leaf(1), "one-a");
    assert_eq!(t.leaf(2), "more");
    assert_eq!(t.before(2), Some("s2"));
    assert_eq!(t.path(3), [0, 2, 3]);
}

#[test]
fn what_follows_the_head_is_set_aside() {
    let t = forked();
    assert_eq!(
        t.set_aside("two-a"),
        Some(SetAside {
            restore: "more".into(),
            messages: 1,
            branches: 1,
            first: Some(("More".into(), "more".into())),
        })
    );
    let both = t.set_aside("a2").unwrap();
    assert_eq!((both.branches, both.messages), (2, 3));
    // The end of a branch, a closing system event, or an unknown event.
    assert_eq!(t.set_aside("more"), None);
    assert_eq!(t.set_aside("one-a"), None);
    assert_eq!(t.set_aside("newer"), None);
    // The rest of a run has no message of yours in it.
    let run = tree(&[
        ("ask", "", UserMessage, "Ask"),
        ("a1", "ask", AssistantMessage, "One"),
        ("a2", "a1", AssistantMessage, "Two"),
        ("done", "a2", SystemEvent, ""),
    ]);
    let rest = run.set_aside("a1").unwrap();
    assert_eq!((rest.messages, rest.restore.as_str()), (0, "done"));
    assert_eq!(run.set_aside("a2"), None);
}

#[test]
fn an_edited_first_message_is_another_root() {
    let t = tree(&[("a", "", UserMessage, "A"), ("b", "", UserMessage, "B")]);
    assert_eq!(t.roots(), [0, 1]);
    assert_eq!(t.others("a"), 1);
    assert_eq!(t.before(1), None);
}

#[test]
fn a_brief_drops_markdown_marks_and_stops() {
    assert_eq!(
        brief("# Title\n\n**Use** `x`\n```rs\ncode"),
        "Title\nUse x\ncode"
    );
    let long = brief(&"é".repeat(5000));
    assert!(long.len() < BRIEF_CHARS + 8 && long.ends_with('…'));
}
