use super::rows::RowKind;
use super::rows::ToolRow;
use super::*;
use nerve_client::contracts::ConversationEvent;
use serde_json::{Value, json};

fn event(value: Value) -> ConversationEvent {
    serde_json::from_value(value).expect("valid event")
}

fn base(
    id: &str,
    seq: u64,
    previous: Option<&str>,
    turn: Option<&str>,
    kind: &str,
    payload: Value,
) -> Value {
    json!({
        "id": id, "conversationId": "conv_1", "sequence": seq, "previousEventId": previous,
        "turnId": turn, "inputId": null, "createdAt": "2026-12-16T10:00:00.000Z",
        "type": kind, "llmRepresentation": if kind == "user_message" { "user" } else if kind == "assistant_message" { "assistant" } else if kind == "tool_call_response" { "tool_result" } else if kind == "compaction" { "user" } else { "none" },
        "payload": payload,
    })
}

fn user(id: &str, seq: u64, previous: Option<&str>, text: &str) -> ConversationEvent {
    event(base(
        id,
        seq,
        previous,
        Some("turn_0"),
        "user_message",
        json!({ "text": text, "originalText": text, "source": "user", "senderConversationId": null }),
    ))
}

fn assistant_in(
    id: &str,
    seq: u64,
    previous: &str,
    turn: Option<&str>,
    content: Value,
) -> ConversationEvent {
    event(base(
        id,
        seq,
        Some(previous),
        turn,
        "assistant_message",
        json!({
            "content": content, "api": "x", "provider": "p", "model": "m",
            "usage": { "input": 10, "output": 0, "cacheRead": 5, "cacheWrite": 1, "totalTokens": 0,
                       "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 } },
            "stopReason": "toolUse",
        }),
    ))
}

fn assistant(id: &str, seq: u64, previous: &str, content: Value) -> ConversationEvent {
    assistant_in(id, seq, previous, Some("turn_1"), content)
}

fn response(
    id: &str,
    seq: u64,
    previous: &str,
    provider_call_id: Option<&str>,
    tool_call_id: &str,
    outcome: &str,
) -> ConversationEvent {
    event(base(
        id,
        seq,
        Some(previous),
        Some("turn_1"),
        "tool_call_response",
        json!({
            "arguments": { "command": "ls" }, "assetIds": [], "assistantEventId": null,
            "contentIndex": null, "origin": if provider_call_id.is_some() { "model" } else { "user" },
            "outcome": outcome, "providerCallId": provider_call_id, "resolutionRequestId": null,
            "supervision": null, "interactionResolution": null, "toolCallId": tool_call_id, "toolName": "bash",
            "userProjection": { "argsPreview": "ls", "resultPreview": { "text": "done" } },
        }),
    ))
}

fn system(id: &str, seq: u64, previous: &str, payload: Value) -> ConversationEvent {
    event(base(
        id,
        seq,
        Some(previous),
        Some("turn_1"),
        "system_event",
        payload,
    ))
}

fn delta(value: Value) -> LiveDelta {
    serde_json::from_value(value).expect("valid delta")
}

fn text_delta(turn: &str, index: u64, text: &str) -> LiveDelta {
    delta(json!({ "type": "assistant_text", "turnId": turn, "contentIndex": index, "delta": text }))
}

fn thinking_delta(turn: &str, index: u64, text: &str) -> LiveDelta {
    delta(
        json!({ "type": "assistant_thinking", "turnId": turn, "contentIndex": index, "delta": text }),
    )
}

fn progress(tool_call_id: &str, chunk: &str) -> LiveDelta {
    delta(
        json!({ "type": "tool_progress", "toolCallId": tool_call_id, "update": { "chunk": chunk, "stream": "stdout" } }),
    )
}

fn tool_call(id: &str, provider: Option<&str>, state: &str) -> ToolCall {
    serde_json::from_value(json!({
        "arguments": {}, "assistantEventId": null, "contentIndex": null, "conversationId": "conv_1",
        "executionClaim": null, "id": id, "interaction": null,
        "origin": if provider.is_some() { "model" } else { "user" },
        "providerCallId": provider, "state": state, "supervision": null, "interactionResolution": null, "toolName": "bash",
        "turnId": "turn_1", "updatedAt": "2026-12-16T10:00:00.000Z",
    }))
    .expect("valid tool call")
}

fn bash_call(call_id: &str) -> Value {
    json!({ "type": "toolCall", "id": call_id, "name": "bash", "arguments": { "command": "ls -la" } })
}

fn with_user() -> Transcript {
    Transcript::new(vec![user("evt_1", 1, None, "hi")], Some("evt_1".into()))
}

fn tool(transcript: &Transcript, ix: usize) -> ToolRow {
    match &transcript.rows()[ix].kind {
        RowKind::Tool(tool) => (**tool).clone(),
        other => panic!("row {ix} is not a tool: {other:?}"),
    }
}

#[test]
fn builds_rows_and_matches_tool_results() {
    let mut transcript = with_user();
    transcript.append(assistant(
        "evt_2",
        2,
        "evt_1",
        json!([{ "type": "text", "text": "Looking" }, bash_call("call_1")]),
    ));
    assert_eq!(transcript.len(), 3);
    assert_eq!(
        transcript.rows()[0].kind,
        RowKind::User {
            text: "hi".into(),
            queued: None,
            event_id: Some("evt_1".into())
        }
    );
    assert_eq!(
        transcript.rows()[1].kind,
        RowKind::Text {
            text: "Looking".into(),
            streaming: false
        }
    );
    let call = tool(&transcript, 2);
    assert_eq!(call.arguments.get("command"), Some(&json!("ls -la")));
    assert_eq!(call.status, ToolStatus::Pending);

    transcript.append(response(
        "evt_3",
        3,
        "evt_2",
        Some("call_1"),
        "tool_1",
        "completed",
    ));
    let call = tool(&transcript, 2);
    assert_eq!(call.status, ToolStatus::Completed);
    assert_eq!(call.record_id.as_deref(), Some("tool_1"));
    assert_eq!(call.arguments.get("command"), Some(&json!("ls")));
    assert_eq!(
        call.finished_at.as_deref(),
        Some("2026-12-16T10:00:00.000Z")
    );
}

#[test]
fn events_off_the_head_path_are_ignored() {
    let mut transcript = with_user();
    assert!(
        transcript
            .append(user("evt_9", 9, Some("evt_0"), "other branch"))
            .is_empty()
    );
    assert!(
        transcript
            .append(user("evt_1", 1, None, "duplicate"))
            .is_empty()
    );
    assert_eq!(transcript.len(), 1);
    assert_eq!(transcript.head(), Some("evt_1"));
}

#[test]
fn live_text_streams_until_the_stored_message_arrives() {
    let mut transcript = with_user();
    transcript.apply_live(text_delta("turn_1", 0, "Hel"));
    transcript.apply_live(text_delta("turn_1", 0, "lo"));
    assert_eq!(
        transcript.rows()[1].kind,
        RowKind::Text {
            text: "Hello".into(),
            streaming: true
        }
    );
    transcript.append(assistant(
        "evt_2",
        2,
        "evt_1",
        json!([{ "type": "text", "text": "Hello" }]),
    ));
    assert!(
        transcript
            .apply_live(text_delta("turn_1", 0, "late"))
            .is_empty()
    );
    assert_eq!(transcript.len(), 2);
    assert_eq!(
        transcript.rows()[1].kind,
        RowKind::Text {
            text: "Hello".into(),
            streaming: false
        }
    );
}

#[test]
fn a_draft_keeps_its_key_when_the_stored_message_replaces_it() {
    let mut transcript = with_user();
    transcript.apply_live(text_delta("turn_1", 0, "Hello"));
    transcript.apply_live(delta(json!({
        "type": "tool_call_arguments", "turnId": "turn_1", "contentIndex": 1, "name": "bash",
        "providerCallId": "call_1", "partialArgsText": "{\"command\":\"l",
    })));
    let text_key = transcript.rows()[1].key.clone();
    let tool_key = transcript.rows()[2].key.clone();
    let text_version = transcript.rows()[1].version;
    assert_eq!(
        text_key,
        RowKey::Block {
            turn_id: "turn_1".into(),
            index: 0
        }
    );
    assert_eq!(tool_key, RowKey::Tool(ToolKey::Provider("call_1".into())));
    let drafting = tool(&transcript, 2);
    assert_eq!(drafting.status, ToolStatus::Drafting);
    assert_eq!(drafting.partial_args.as_deref(), Some("{\"command\":\"l"));

    transcript.take_changes();
    let changes = transcript.append(assistant(
        "evt_2",
        2,
        "evt_1",
        json!([{ "type": "text", "text": "Hello" }, bash_call("call_1")]),
    ));
    // Same rows in the same places: updated in place, nothing spliced.
    assert_eq!(changes, vec![RowChange::Updated(1), RowChange::Updated(2)]);
    assert_eq!(transcript.rows()[1].key, text_key);
    assert_eq!(transcript.rows()[2].key, tool_key);
    assert!(transcript.rows()[1].version > text_version);
    assert_eq!(tool(&transcript, 2).status, ToolStatus::Pending);
    assert_eq!(tool(&transcript, 2).partial_args, None);
}

#[test]
fn a_stored_message_without_a_turn_id_is_keyed_by_its_event() {
    let mut transcript = with_user();
    transcript.append(assistant_in(
        "evt_2",
        2,
        "evt_1",
        None,
        json!([{ "type": "text", "text": "Hi" }, { "type": "text", "text": "  " }, { "type": "text", "text": "There" }]),
    ));
    assert_eq!(
        transcript.rows()[1].key,
        RowKey::Event {
            event_id: "evt_2".into(),
            index: 0
        }
    );
    assert_eq!(
        transcript.rows()[2].key,
        RowKey::Event {
            event_id: "evt_2".into(),
            index: 2
        }
    );
}

#[test]
fn a_user_origin_tool_call_is_keyed_by_its_record_id() {
    let mut transcript = with_user();
    let changes = transcript.append(response("evt_2", 2, "evt_1", None, "tool_7", "completed"));
    assert_eq!(
        changes,
        vec![RowChange::Splice {
            range: 1..1,
            count: 1
        }]
    );
    assert_eq!(
        transcript.rows()[1].key,
        RowKey::Tool(ToolKey::Record("tool_7".into()))
    );
    let call = tool(&transcript, 1);
    assert_eq!(call.record_id.as_deref(), Some("tool_7"));
    assert_eq!(call.status, ToolStatus::Completed);
    assert_eq!(call.arguments.get("command"), Some(&json!("ls")));
}

#[test]
fn tool_output_waits_for_the_call_id_mapping() {
    let mut transcript = with_user();
    transcript.append(assistant("evt_2", 2, "evt_1", json!([bash_call("call_1")])));

    // Before the mapping: buffered, no row changes.
    assert!(transcript.apply_live(progress("tool_1", "one ")).is_empty());
    assert!(tool(&transcript, 1).live_output.is_empty());

    // The mapping attaches what arrived.
    let changes = transcript.set_tool_state(tool_call("tool_1", Some("call_1"), "running"));
    assert_eq!(changes, vec![RowChange::Updated(1)]);
    assert_eq!(tool(&transcript, 1).live_output.combined().text(), "one ");
    assert_eq!(tool(&transcript, 1).status, ToolStatus::Running);

    // After the mapping: appended to the row.
    let changes = transcript.apply_live(progress("tool_1", "two"));
    assert_eq!(changes, vec![RowChange::Updated(1)]);
    let output = tool(&transcript, 1).live_output;
    assert_eq!(output.combined().text(), "one two");
    assert_eq!(output.stream("stdout").unwrap().text(), "one two");

    // The stored response replaces live output; late chunks are ignored.
    transcript.append(response(
        "evt_3",
        3,
        "evt_2",
        Some("call_1"),
        "tool_1",
        "completed",
    ));
    assert!(tool(&transcript, 1).live_output.is_empty());
    assert!(transcript.apply_live(progress("tool_1", "late")).is_empty());
    assert!(tool(&transcript, 1).live_output.is_empty());
}

#[test]
fn tool_status_follows_states_and_the_response() {
    let mut transcript = with_user();
    transcript.append(assistant("evt_2", 2, "evt_1", json!([bash_call("call_1")])));
    let status = |t: &Transcript| tool(t, 1).status;
    assert_eq!(status(&transcript), ToolStatus::Pending);

    transcript.set_tool_state(tool_call("tool_1", Some("call_1"), "awaiting_approval"));
    assert_eq!(status(&transcript), ToolStatus::AwaitingApproval);
    transcript.set_tool_state(tool_call("tool_1", Some("call_1"), "awaiting_input"));
    assert_eq!(status(&transcript), ToolStatus::AwaitingInput);
    transcript.set_tool_state(tool_call("tool_1", Some("call_1"), "running"));
    assert_eq!(status(&transcript), ToolStatus::Running);
    transcript.remove_tool_state("tool_1");
    assert_eq!(status(&transcript), ToolStatus::Pending);

    transcript.set_tool_state(tool_call("tool_1", Some("call_1"), "running"));
    transcript.append(response(
        "evt_3",
        3,
        "evt_2",
        Some("call_1"),
        "tool_1",
        "denied",
    ));
    assert_eq!(status(&transcript), ToolStatus::Denied);
    // A late state notice cannot unsettle the row.
    assert!(
        transcript
            .set_tool_state(tool_call("tool_1", Some("call_1"), "running"))
            .is_empty()
    );
    assert_eq!(status(&transcript), ToolStatus::Denied);
}

#[test]
fn deltas_touch_only_the_tail() {
    let mut transcript = with_user();
    let mut previous = "evt_1".to_string();
    for n in 2..=21 {
        let id = format!("evt_{n}");
        transcript.append(assistant(
            &id,
            n,
            &previous,
            json!([{ "type": "text", "text": format!("message {n}") }]),
        ));
        previous = id;
    }
    assert_eq!(transcript.len(), 21);
    let versions: Vec<u64> = transcript.rows().iter().map(|r| r.version).collect();
    transcript.take_changes();

    // A new live turn: one new row at the end, then in-place updates of it.
    let first = transcript.apply_live(text_delta("turn_9", 0, "a"));
    assert_eq!(
        first,
        vec![RowChange::Splice {
            range: 21..21,
            count: 1
        }]
    );
    for _ in 0..50 {
        assert_eq!(
            transcript.apply_live(text_delta("turn_9", 0, "b")),
            vec![RowChange::Updated(21)]
        );
    }
    let after: Vec<u64> = transcript.rows()[..21].iter().map(|r| r.version).collect();
    assert_eq!(after, versions);

    assert_eq!(transcript.take_changes().len(), 51);
    assert!(!transcript.has_changes());
}

#[test]
fn consecutive_thinking_blocks_form_one_row() {
    let mut transcript = with_user();
    transcript.append(assistant(
        "evt_2",
        2,
        "evt_1",
        json!([
            { "type": "thinking", "thinking": "first" },
            { "type": "thinking", "thinking": "second" },
            { "type": "text", "text": "answer" },
            { "type": "thinking", "thinking": "third" },
        ]),
    ));
    let kinds: Vec<&RowKind> = transcript.rows().iter().map(|r| &r.kind).collect();
    assert_eq!(transcript.len(), 4);
    assert_eq!(
        kinds[1],
        &RowKind::ThinkingGroup {
            parts: vec!["first".into(), "second".into()],
            streaming: false,
            redacted: false
        }
    );
    assert_eq!(
        transcript.rows()[1].key,
        RowKey::Block {
            turn_id: "turn_1".into(),
            index: 0
        }
    );
    assert_eq!(
        transcript.rows()[3].key,
        RowKey::Block {
            turn_id: "turn_1".into(),
            index: 3
        }
    );

    // Live thinking groups the same way.
    let mut live = with_user();
    live.apply_live(thinking_delta("turn_2", 0, "one"));
    live.apply_live(thinking_delta("turn_2", 1, "two"));
    assert_eq!(live.len(), 2);
    assert_eq!(
        live.rows()[1].kind,
        RowKind::ThinkingGroup {
            parts: vec!["one".into(), "two".into()],
            streaming: true,
            redacted: false
        }
    );
}

#[test]
fn notices_and_context_come_from_stored_events() {
    let mut transcript = with_user();
    transcript.append(assistant(
        "evt_2",
        2,
        "evt_1",
        json!([{ "type": "text", "text": "x" }]),
    ));
    let context = transcript.context_tokens().expect("a response was seen");
    assert_eq!(context.tokens, 16);
    assert_eq!(context.model_id, "m");

    transcript.apply_live(text_delta("turn_2", 0, "draft"));
    assert_eq!(transcript.len(), 3);
    transcript.append(system(
        "evt_3",
        3,
        "evt_2",
        json!({ "subtype": "execution_state", "transition": "failed", "executionId": "x",
                "failure": { "message": "boom" } }),
    ));
    // The terminal state clears the drafts and shows the failure.
    assert_eq!(transcript.len(), 3);
    let RowKind::RunStatus(status) = &transcript.rows()[2].kind else {
        panic!("expected a run status");
    };
    assert_eq!(status.badge, "run_failed");
    assert_eq!(status.error.as_deref(), Some("boom"));

    transcript.append(event(base(
        "evt_4",
        4,
        Some("evt_3"),
        None,
        "compaction",
        json!({ "summary": "s", "firstKeptEventId": null, "tokensBefore": 9, "details": null }),
    )));
    assert!(transcript.context_tokens().is_none());
    let RowKind::Compaction(card) = &transcript.rows()[3].kind else {
        panic!("expected a compaction");
    };
    assert_eq!(card.badge, "compacted");
    assert_eq!(card.details.as_ref().map(|d| d.text.as_str()), Some("s"));
}

#[test]
fn clearing_live_state_drops_the_drafts() {
    let mut transcript = with_user();
    transcript.apply_live(text_delta("turn_1", 0, "x"));
    assert_eq!(transcript.len(), 2);
    let changes = transcript.clear_live();
    assert_eq!(
        changes,
        vec![RowChange::Splice {
            range: 1..2,
            count: 0
        }]
    );
    assert_eq!(transcript.len(), 1);
}

#[test]
fn rows_anchor_to_their_stored_event() {
    let mut transcript = with_user();
    transcript.append(assistant(
        "evt_2",
        2,
        "evt_1",
        json!([{ "type": "text", "text": "Looking" }, bash_call("call_1")]),
    ));
    let anchor = |ix: usize, transcript: &Transcript| {
        transcript
            .anchor(&transcript.rows()[ix].key)
            .map(|a| (a.event_id.clone(), a.previous_event_id.clone()))
    };
    assert_eq!(anchor(0, &transcript), Some(("evt_1".into(), None)));
    assert_eq!(
        anchor(1, &transcript),
        Some(("evt_2".into(), Some("evt_1".into())))
    );
    // An open call anchors to its assistant message, a settled one to its
    // response (the web's `anchorEntryId`).
    assert_eq!(
        anchor(2, &transcript),
        Some(("evt_2".into(), Some("evt_1".into())))
    );
    transcript.append(response(
        "evt_3",
        3,
        "evt_2",
        Some("call_1"),
        "tool_1",
        "completed",
    ));
    assert_eq!(
        anchor(2, &transcript),
        Some(("evt_3".into(), Some("evt_2".into())))
    );
    // Drafts have no stored event.
    transcript.apply_live(text_delta("turn_2", 0, "Hel"));
    assert_eq!(anchor(3, &transcript), None);
}

#[test]
fn anchors_skip_hidden_cache_refreshes() {
    let warm = system(
        "evt_2",
        2,
        "evt_1",
        json!({ "subtype": "cache_warm", "api": "x", "provider": "p", "model": "m",
                "usage": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 0,
                           "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 } } }),
    );
    let mut transcript = with_user();
    transcript.append(warm);
    transcript.append(user("evt_3", 3, Some("evt_2"), "again"));
    let last = transcript.rows().last().expect("user row");
    let anchor = transcript.anchor(&last.key).expect("stored");
    assert_eq!(anchor.event_id, "evt_3");
    assert_eq!(anchor.previous_event_id.as_deref(), Some("evt_1"));
}

#[test]
fn a_loaded_call_that_never_ran_has_no_row() {
    // A fork copies the path, including calls that never got a response.
    // The web builds cards only from responses and snapshot calls.
    let history = vec![
        assistant(
            "evt_2",
            2,
            "evt_1",
            json!([
                bash_call("answered"),
                bash_call("open"),
                bash_call("orphan")
            ]),
        ),
        user("evt_1", 1, None, "hi"),
    ];
    let mut with_response = history.clone();
    with_response.insert(
        0,
        response("evt_3", 3, "evt_2", Some("answered"), "rec_1", "completed"),
    );
    let transcript = Transcript::loaded(
        with_response,
        Some("evt_3".into()),
        vec![tool_call("rec_2", Some("open"), "running")],
    );
    let names: Vec<_> = transcript
        .rows()
        .iter()
        .filter_map(|r| match &r.kind {
            RowKind::Tool(t) => Some(t.key.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        names,
        vec![
            ToolKey::Provider("answered".into()),
            ToolKey::Provider("open".into())
        ]
    );
    // Live, the assistant message arrives before the call's state.
    let mut live = Transcript::loaded(
        vec![user("evt_1", 1, None, "hi")],
        Some("evt_1".into()),
        Vec::new(),
    );
    live.append(assistant("evt_2", 2, "evt_1", json!([bash_call("fresh")])));
    assert!(matches!(live.rows().last().unwrap().kind, RowKind::Tool(_)));
}

#[test]
fn a_model_result_without_its_call_on_the_path_has_no_row() {
    // A late result of a call made on another branch: the web places cards
    // only where the call was made, so it shows none.
    let history = vec![
        response("evt_2", 2, "evt_1", Some("elsewhere"), "rec_1", "completed"),
        user("evt_1", 1, None, "hi"),
    ];
    let transcript = Transcript::loaded(history, Some("evt_2".into()), Vec::new());
    assert!(
        !transcript
            .rows()
            .iter()
            .any(|r| matches!(r.kind, RowKind::Tool(_)))
    );
}

#[test]
fn an_event_the_history_already_holds_is_not_added_again() {
    let first = user("evt_1", 1, None, "Hello");
    // Newest first; the snapshot's head is older than the history.
    let mut transcript = Transcript::loaded(vec![first.clone()], None, Vec::new());
    assert!(transcript.append(first).is_empty());
    assert_eq!(transcript.len(), 1);
    assert_eq!(transcript.head(), Some("evt_1"));
}

/// The server also cuts pages by size, so a short page can have older events.
#[test]
fn only_the_first_event_ends_the_history() {
    let first = user("a", 1, None, "first");
    let second = user("b", 2, Some("a"), "second");
    assert_eq!(older_than(std::slice::from_ref(&second)), Some("b".into()));
    assert_eq!(older_than(&[second, first]), None);
    assert_eq!(older_than(&[]), None);
}
