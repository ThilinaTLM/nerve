//! Ported from `ask-user-state.test.ts`, `subagent-entities.test.ts`,
//! `subagent-result-parser.test.ts`, `subagent-presentation.test.ts` and the
//! approval and plan review rules of `ApprovalPrompt.svelte` and
//! `PlanPresentToolView.svelte`.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;
use crate::transcript::rows::{LiveOutput, ToolKey};

fn row(name: &str, status: ToolStatus, args: Value, result: Value) -> ToolRow {
    ToolRow {
        key: ToolKey::Provider("call".into()),
        record_id: Some("tool_call".into()),
        name: name.into(),
        arguments: args.as_object().cloned().unwrap_or_default(),
        partial_args: None,
        status,
        args_preview: args,
        result_preview: result,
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

fn interaction(value: Value) -> Option<ToolCallInteraction> {
    Some(serde_json::from_value(value).expect("interaction"))
}

// --- ask_user ---------------------------------------------------------------

#[test]
fn normalizes_the_new_id_less_and_legacy_flat_argument_shapes() {
    let current = questions_from_args(&json!({ "questions": [
        { "id": "db", "question": "Which database?", "options": [{ "label": "SQLite", "recommended": true }] },
    ] }));
    assert_eq!(current[0].id, "db");
    assert_eq!(current[0].options[0].label.as_deref(), Some("SQLite"));
    assert!(current[0].options[0].recommended);

    let idless =
        questions_from_args(&json!({ "questions": [{ "question": "A?" }, { "question": "B?" }] }));
    let ids: Vec<&str> = idless.iter().map(|q| q.id.as_str()).collect();
    assert_eq!(ids, ["q1", "q2"]);

    let legacy = questions_from_args(&json!({ "question": "Old?", "context": "ctx" }));
    assert_eq!(legacy[0].id, "answer");
    assert_eq!(legacy[0].context.as_deref(), Some("ctx"));
}

#[test]
fn merges_recorded_results_skipped_questions_and_dismissal_by_id() {
    let args = json!({ "questions": [{ "question": "A?" }, { "question": "B?" }] });
    let view = ask_user_view(
        &args,
        &json!({ "questions": [
            { "id": "q1", "question": "A?", "answer": { "option": "Yes", "text": "why" } },
            { "id": "q2", "question": "B?", "skipped": true },
        ] }),
    );
    assert_eq!(
        view.questions[0].answer,
        Some(Answer {
            option: Some("Yes".into()),
            text: Some("why".into())
        })
    );
    assert!(view.questions[1].skipped);
    assert!(!view.dismissed);

    let dismissed = ask_user_view(
        &args,
        &json!({ "questions": [{ "id": "q1", "question": "A?" }], "dismissed": true }),
    );
    assert!(dismissed.dismissed);
    assert_eq!(dismissed.questions.len(), 2);
}

#[test]
fn renders_a_legacy_flat_result_as_one_answered_question() {
    let view = ask_user_view(
        &json!({ "question": "Which manager?" }),
        &json!({ "question": "Which manager?", "response": "pnpm" }),
    );
    assert_eq!(view.questions.len(), 1);
    assert_eq!(
        view.questions[0].answer,
        Some(Answer {
            option: None,
            text: Some("pnpm".into())
        })
    );
    assert!(!view.dismissed);
}

#[test]
fn streamed_arguments_expose_open_questions_and_options_as_gaps() {
    let source = ArgSource::new(
        None,
        Some(
            r#"{"questions":[{"id":"a","question":"Pick one?","options":[{"label":"X"},{"label":"Y","descr"#,
        ),
        &Value::Null,
    );
    let questions = draft_questions(&source);
    assert_eq!(questions.len(), 1);
    assert_eq!(questions[0].question.as_deref(), Some("Pick one?"));
    assert_eq!(questions[0].options[0].label.as_deref(), Some("X"));
    assert_eq!(questions[0].options[1].label.as_deref(), Some("Y"));
    assert_eq!(questions[0].context, None);
}

#[test]
fn projects_answers_trimmed_keeping_options_and_omitting_empty_questions() {
    let draft = |option: Option<&str>, text: &str| AnswerDraft {
        option: option.map(str::to_string),
        text: text.into(),
    };
    let drafts = HashMap::from([
        ("a".to_string(), draft(Some("Yes"), "  because  ")),
        ("b".to_string(), draft(None, "   ")),
        ("c".to_string(), draft(None, " free ")),
        ("d".to_string(), draft(Some("Only"), "")),
        ("stray".to_string(), draft(None, "ignored")),
    ]);
    let answers = project_answers(&["a", "b", "c", "d"], &drafts);
    let answer = |option: Option<&str>, text: Option<&str>| Answer {
        option: option.map(str::to_string),
        text: text.map(str::to_string),
    };
    assert_eq!(
        answers,
        vec![
            ("a".to_string(), answer(Some("Yes"), Some("because"))),
            ("c".to_string(), answer(None, Some("free"))),
            ("d".to_string(), answer(Some("Only"), None)),
        ]
    );
}

#[test]
fn question_phase_waiting_answered_skipped_dismissed() {
    let text = Answer {
        option: None,
        text: Some("x".into()),
    };
    assert_eq!(question_phase(true, true, false, None), AskPhase::Waiting);
    assert_eq!(question_phase(false, false, false, None), AskPhase::Idle);
    assert_eq!(
        question_phase(false, true, false, Some(&text)),
        AskPhase::Answered
    );
    assert_eq!(question_phase(false, true, false, None), AskPhase::Skipped);
    assert_eq!(question_phase(false, true, true, None), AskPhase::Dismissed);
}

#[test]
fn pending_questions_come_from_the_interaction() {
    let pending = interaction(json!({
        "kind": "user_input",
        "request": { "questions": [{ "id": "q1", "question": "What should the app be called?" }] },
    }))
    .unwrap();
    let questions = questions_from_interaction(&pending).expect("pending");
    assert_eq!(
        questions[0].question.as_deref(),
        Some("What should the app be called?")
    );
    assert!(questions[0].options.is_empty());

    let resolved = interaction(json!({
        "kind": "user_input",
        "request": { "questions": [{ "id": "q1", "question": "?" }] },
        "resolution": { "kind": "user_input", "answers": { "q1": { "text": "x" } } },
    }))
    .unwrap();
    assert_eq!(questions_from_interaction(&resolved), None);
}

// --- plan_present -----------------------------------------------------------

#[test]
fn a_pending_review_reads_the_interaction_and_echoes_its_confirmation() {
    let mut call = row(
        "plan_present",
        ToolStatus::AwaitingInput,
        json!({ "file_path": "/plans/a.md" }),
        Value::Null,
    );
    call.interaction = interaction(json!({
        "kind": "plan_review",
        "request": {
            "targetProfile": { "name": "developer", "digest": "d1", "scope": "project" },
            "expectedRevision": 3, "expectedDigest": "abc", "assetId": "asset_1",
            "path": "/plans/a.md", "title": "a.md", "summary": "# Short", "content": "# Plan\n\nSteps",
        },
    }));
    let review = plan_review(&call).expect("review");
    assert_eq!(review.status, PlanStatus::Pending);
    assert_eq!(review.content, "# Plan\n\nSteps");
    assert_eq!(review.target_profile_name.as_deref(), Some("developer"));
    let resolution = plan_accept_resolution(
        review.confirmation.as_ref().unwrap(),
        "input_1",
        None,
        Some("high".into()),
    );
    assert_eq!(resolution["confirmation"]["expectedRevision"], json!(3));
    assert_eq!(
        resolution["confirmation"]["targetProfile"]["name"],
        json!("developer")
    );
    assert_eq!(
        resolution["confirmation"]["choices"],
        json!({ "reasoningLevel": "high" })
    );
}

#[test]
fn a_settled_review_reads_its_status_from_the_result() {
    let accepted = row(
        "plan_present",
        ToolStatus::Completed,
        json!({ "file_path": "/plans/a.md" }),
        json!({ "content": "Plan approved.", "details": { "decision": "approve" },
                "review": { "id": "tool_1", "status": "accepted", "content": "# Plan", "planPath": "/plans/a.md" } }),
    );
    let review = plan_review(&accepted).unwrap();
    assert_eq!(review.status, PlanStatus::Accepted);
    assert_eq!(review.status.chip().unwrap().text, "Accepted");

    let legacy = row(
        "plan_present",
        ToolStatus::Completed,
        json!({}),
        json!({ "review": { "id": "r" }, "outcome": "changes_requested", "feedback": "Rejected from UI." }),
    );
    assert_eq!(
        plan_review(&legacy).unwrap().status,
        PlanStatus::ChangesRequested
    );

    let failed = row(
        "plan_present",
        ToolStatus::Failed,
        json!({}),
        json!({ "content": "ENOENT" }),
    );
    assert_eq!(plan_review(&failed), None);
    assert_eq!(plan_summary(&failed).as_deref(), Some("ENOENT"));
}

#[test]
fn plan_preview_keeps_the_first_lines() {
    assert_eq!(plan_preview("a\nb\nc", 2), "a\nb");
    assert_eq!(plan_preview("a\nb", 2), "a\nb");
}

// --- sub-agents -------------------------------------------------------------

fn assignments() -> Vec<Assignment> {
    vec![
        Assignment {
            name: "a".into(),
            profile: Some("coder".into()),
            prompt: "do a".into(),
            ..Assignment::default()
        },
        Assignment {
            name: "b".into(),
            prompt: "do b".into(),
            ..Assignment::default()
        },
    ]
}

#[test]
fn keeps_one_keyed_row_per_assignment_and_surfaces_rejection_reasons() {
    let items = prompt_entities(
        &assignments(),
        Some(&json!({ "assignments": [
            { "name": "a", "disposition": "follow_up" },
            { "name": "b", "disposition": "rejected", "reason": "no such profile" },
        ] })),
    );
    let keys: Vec<&str> = items.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, ["0", "1"]);
    assert!(items[0].follow_up);
    assert_eq!(items[1].status.as_ref().unwrap().tone, Tone::Destructive);
    assert_eq!(items[1].outcome.as_deref(), Some("no such profile"));
    assert_eq!(items[1].body.as_deref(), Some("do b"));
    assert_eq!(items[1].agent_name, None);
}

#[test]
fn falls_back_to_the_argument_rows_before_any_result() {
    let items = prompt_entities(&assignments(), None);
    assert_eq!(items[0].body.as_deref(), Some("do a"));
    assert_eq!(items[0].status, None);
}

#[test]
fn formats_status_context_and_activity_from_details() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:01:00Z")
        .unwrap()
        .timestamp_millis();
    let rows = parse_status_listing(
        None,
        Some(&json!({ "agents": [
            { "name": "a", "state": "running", "contextPercent": 33.6, "lastActivityAt": "2026-01-01T00:00:40Z" },
        ] })),
    );
    let items = status_entities(&rows, true, now);
    assert_eq!(items[0].body.as_deref(), Some("ctx 34% · active 20s ago"));
    assert_eq!(items[0].status.as_ref().unwrap().tone, Tone::Info);
    assert_eq!(active_ago("garbage", now), None);
}

#[test]
fn fills_persistent_argument_rows_from_a_settled_stop_result() {
    let call = row(
        "subagent_stop",
        ToolStatus::Completed,
        json!({ "names": ["a", "b"] }),
        json!({ "content": "a: stopped", "details": { "results": [
            { "name": "a", "outcome": "stopped", "runMs": 2000 },
            { "name": "b", "outcome": "not_found" },
        ] } }),
    );
    let (rows, _) = argument_entities(&call);
    let items = enrich_entities(&call, rows);
    assert_eq!(items[0].body.as_deref(), Some("stopped · ran 2.0s"));
    assert_eq!(items[1].status.as_ref().unwrap().tone, Tone::Warning);
    assert_eq!(items[1].key, "1");
}

#[test]
fn keeps_exact_row_text_and_fills_only_what_a_truncated_preview_lost() {
    let call = row(
        "subagent_prompt",
        ToolStatus::Completed,
        json!({ "assignments": [
            { "name": "a", "profile": "developer", "prompt": "do a (head)" },
            { "name": "", "profile": "", "prompt": "" },
        ] }),
        json!({ "content": "a (developer): created\nb (explore): created", "details": { "assignments": [
            { "name": "a", "profile": "developer", "disposition": "created" },
            { "name": "b", "profile": "explore", "disposition": "created" },
        ] } }),
    );
    let items = enrich_entities(
        &call,
        vec![
            EntityItem {
                key: "0".into(),
                title: Some("a".into()),
                body: Some("do a (full)".into()),
                agent_name: Some("a".into()),
                ..EntityItem::default()
            },
            EntityItem {
                key: "1".into(),
                title: Some(String::new()),
                detail: Some(String::new()),
                body: Some(String::new()),
                agent_name: Some(String::new()),
                ..EntityItem::default()
            },
        ],
    );
    assert_eq!(items[0].body.as_deref(), Some("do a (full)"));
    assert_eq!(items[1].title.as_deref(), Some("b"));
    assert_eq!(items[1].detail.as_deref(), Some("explore"));
    assert_eq!(items[1].body, None);
    assert_eq!(items[1].agent_name.as_deref(), Some("b"));
    assert_eq!(items[1].status.as_ref().unwrap().label, "created");
}

#[test]
fn reports_stop_outcome_with_run_duration() {
    let items = stop_entities(
        &["a".into()],
        &[StopLine {
            name: "a".into(),
            outcome: "stopped".into(),
            run_ms: Some(94_000.),
            reason: None,
        }],
    );
    assert_eq!(items[0].body.as_deref(), Some("stopped · ran 94.0s"));
}

#[test]
fn reads_one_prompt_result_line_per_assignment() {
    let result =
        "auth-research (explore): created\nrefresh-fix (developer): follow-up queued (running)";
    let lines = parse_prompt_result(Some(result), None);
    assert_eq!(lines.len(), 2);
    assert_eq!(
        (
            lines[0].name.as_str(),
            lines[0].profile.as_deref(),
            lines[0].disposition.as_str()
        ),
        ("auth-research", Some("explore"), "created")
    );
    assert_eq!(lines[1].disposition, "follow_up");
    assert_eq!(lines[1].queued_state.as_deref(), Some("running"));

    let args = json!({ "context": "shared", "assignments": [
        { "name": "auth-research", "profile": "explore", "prompt": "Look" },
        { "name": "Refresh-Fix", "prompt": "Fix" },
        { "prompt": "nameless" },
    ] });
    let joined = subagent_assignments(args.as_object().unwrap(), Some(result), None);
    assert_eq!(joined.len(), 3);
    assert_eq!(joined[0].disposition.as_deref(), Some("created"));
    assert_eq!(joined[1].profile.as_deref(), Some("developer"));
    assert_eq!(joined[1].queued_state.as_deref(), Some("running"));
    assert_eq!(joined[2].name, "");
}

#[test]
fn fills_entries_a_bounded_preview_lost_from_the_result_in_order() {
    let items: Vec<Value> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| json!({ "name": name, "profile": "developer", "disposition": "created" }))
        .collect();
    let details = json!({ "assignments": items });
    let args = json!({ "assignments": [
        { "name": "a", "profile": "developer", "prompt": "do a" },
        { "name": "b", "profile": "developer", "prompt": "do b" },
        { "name": "", "profile": "", "prompt": "" },
    ] });
    let joined = subagent_assignments(args.as_object().unwrap(), None, Some(&details));
    let names: Vec<(&str, Option<&str>, Option<&str>)> = joined
        .iter()
        .map(|a| {
            (
                a.name.as_str(),
                a.profile.as_deref(),
                a.disposition.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        names,
        ["a", "b", "c", "d"].map(|n| (n, Some("developer"), Some("created")))
    );
}

#[test]
fn keeps_assignments_while_the_call_is_unsettled_or_failed() {
    let args = json!({ "assignments": [{ "name": "a", "profile": "explore", "prompt": "x" }] });
    let joined = subagent_assignments(
        args.as_object().unwrap(),
        Some("No sub-agents were created:\n- a: unknown profile"),
        None,
    );
    assert_eq!(
        joined,
        vec![Assignment {
            name: "a".into(),
            profile: Some("explore".into()),
            prompt: "x".into(),
            ..Assignment::default()
        }]
    );
}

#[test]
fn parses_the_status_listing_including_waiting_reasons() {
    let rows = parse_status_listing(
        Some(
            "auth-research · explore · running · ctx 34% · active 20s ago\nrefresh-fix · developer · waiting: 1 background command · ctx 51% · 1m ago\nnot a row",
        ),
        None,
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name, "auth-research");
    assert_eq!(rows[0].context.as_deref(), Some("34%"));
    assert_eq!(rows[0].activity.as_deref(), Some("active 20s ago"));
    assert_eq!(rows[1].state, "waiting: 1 background command");
    assert_eq!(rows[1].activity.as_deref(), Some("1m ago"));
}

#[test]
fn splits_a_single_sub_agents_answer_into_header_and_body() {
    assert_eq!(
        parse_status_detail(Some("a · explore · idle\nFinal response:\nDone")),
        (
            Some("a · explore · idle".into()),
            Some("Final response:\nDone".into())
        )
    );
    assert_eq!(
        parse_status_detail(Some("a · explore · idle")),
        (Some("a · explore · idle".into()), None)
    );
    assert_eq!(parse_status_detail(None), (None, None));
}

#[test]
fn reads_one_stop_line_per_name() {
    let lines = parse_stop_result(Some("a: stopped\nb: was not running"), None);
    let outcomes: Vec<&str> = lines.iter().map(|l| l.outcome.as_str()).collect();
    assert_eq!(outcomes, ["stopped", "already_idle"]);
}

#[test]
fn finds_children_by_assignment_name_regardless_of_case() {
    let agents = vec![SubagentRef {
        id: "c1".into(),
        name: "Auth-Research".into(),
        state: LiveState::Running,
    }];
    assert_eq!(
        find_subagent(&agents, "auth-research").map(|a| a.id.as_str()),
        Some("c1")
    );
    assert_eq!(find_subagent(&agents, "other"), None);
}

#[test]
fn labels_each_live_state() {
    assert_eq!(LiveState::Running.status().label, "working");
    assert_eq!(LiveState::Waiting.status().label, "needs you");
    assert_eq!(LiveState::Idle.status().tone, Tone::Neutral);
    assert_eq!(LiveState::Failed.status().tone, Tone::Destructive);
}

#[test]
fn puts_a_single_subagents_status_facts_in_footer_chips() {
    let view = SubagentView::Status {
        name: Some("stream-backend".into()),
        rows: Vec::new(),
        header: Some("stream-backend · explore · gpt-5 · running · ctx 34k/100k · run 20s".into()),
        body: Some("Investigating streams".into()),
    };
    let (primary, chips) = subagent_chips(&view);
    assert_eq!(primary.as_deref(), Some("stream-backend"));
    let texts: Vec<&str> = chips.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        texts,
        ["explore", "gpt-5", "running", "ctx 34k/100k", "run 20s"]
    );
}

// --- approvals --------------------------------------------------------------

fn approval_row(rules: Value) -> ToolRow {
    let mut call = row(
        "bash",
        ToolStatus::AwaitingApproval,
        json!({ "command": "rm -rf build" }),
        Value::Null,
    );
    call.interaction = interaction(json!({
        "kind": "approval",
        "request": { "reason": "Runs a command", "suggestedRules": rules },
    }));
    call
}

#[test]
fn durable_grants_need_a_suggested_rule() {
    let bare = ApprovalPrompt::of(&approval_row(json!([]))).expect("pending");
    assert!(bare.persist_scopes().is_empty());
    assert_eq!(bare.reviewed_target(), "this request");

    let rule = json!([{ "id": "r1", "effect": "allow",
        "when": { "toolNames": ["bash"], "primaryArgument": { "operator": "equals", "value": "rm -rf build" } } }]);
    let prompt = ApprovalPrompt::of(&approval_row(rule)).unwrap();
    assert_eq!(prompt.persist_scopes(), PersistScope::ALL);
    assert_eq!(prompt.reviewed_target(), "bash: exact rm -rf build");

    let malformed = ApprovalPrompt::of(&approval_row(json!(["not a rule"]))).unwrap();
    assert!(malformed.persist_scopes().is_empty());
}

#[test]
fn only_a_waiting_call_with_an_open_approval_asks() {
    let mut running = approval_row(json!([]));
    running.status = ToolStatus::Running;
    assert_eq!(ApprovalPrompt::of(&running), None);
}

#[test]
fn approval_resolutions_carry_the_scope_only_when_approving() {
    assert_eq!(
        approval_resolution(true, Some(PersistScope::Project)),
        json!({ "kind": "approval", "decision": "approve", "persistScope": "project" })
    );
    assert_eq!(
        approval_resolution(true, None),
        json!({ "kind": "approval", "decision": "approve" })
    );
    assert_eq!(
        approval_resolution(false, Some(PersistScope::User)),
        json!({ "kind": "approval", "decision": "deny" })
    );
}

#[test]
fn send_gate_sends_at_once_when_all_answered() {
    let mut gate = SendGate::default();
    assert_eq!(gate.press(2, 2, 0), SendDecision::Send);
    assert!(!gate.confirming(0));
}

#[test]
fn send_gate_needs_a_second_press_with_unanswered_questions() {
    let mut gate = SendGate::default();
    assert_eq!(gate.press(1, 3, 100), SendDecision::Confirm);
    assert!(gate.confirming(100));
    assert_eq!(gate.press(1, 3, 200), SendDecision::Send);
    assert!(!gate.confirming(200));
}

#[test]
fn send_gate_sends_nothing_when_nothing_is_answered() {
    let mut gate = SendGate::default();
    assert_eq!(gate.press(0, 3, 0), SendDecision::None);
    assert!(!gate.confirming(0));
}

#[test]
fn send_gate_confirm_ends_on_reset_and_after_the_timeout() {
    let mut gate = SendGate::default();
    gate.press(1, 2, 0);
    gate.reset();
    assert!(!gate.confirming(1));
    assert_eq!(gate.press(1, 2, 2), SendDecision::Confirm);

    let mut gate = SendGate::default();
    gate.press(1, 2, 1000);
    assert!(gate.confirming(1000 + CONFIRM_TIMEOUT_MS - 1));
    assert!(!gate.confirming(1000 + CONFIRM_TIMEOUT_MS));
    // A press after the timeout arms again instead of sending.
    assert_eq!(
        gate.press(1, 2, 1000 + CONFIRM_TIMEOUT_MS),
        SendDecision::Confirm
    );
}

#[test]
fn enter_moves_to_the_next_question_and_sends_from_the_last() {
    assert_eq!(enter_action(0, 3), EnterAction::FocusQuestion(1));
    assert_eq!(enter_action(1, 3), EnterAction::FocusQuestion(2));
    assert_eq!(enter_action(2, 3), EnterAction::Send);
    assert_eq!(enter_action(0, 1), EnterAction::Send);
}

#[test]
fn send_button_state_and_label() {
    assert!(send_disabled(false, 0, false));
    assert!(!send_disabled(false, 0, true));
    assert!(send_disabled(true, 2, false));
    assert!(!send_disabled(false, 1, false));
    assert_eq!(send_label(1, 1, false, false, false), "Send");
    assert_eq!(send_label(3, 2, false, false, false), "Send 2/3");
    assert_eq!(send_label(3, 2, true, false, false), "Confirm send 2/3");
    assert_eq!(send_label(3, 2, true, true, false), "Sending…");
    assert_eq!(send_label(3, 2, false, true, true), "Transcribing…");
}

fn stored(option: Option<&str>, text: &str, detail: bool) -> StoredQuestion {
    StoredQuestion {
        option: option.map(str::to_string),
        text: text.to_string(),
        detail,
    }
}

#[test]
fn stored_drafts_drop_empty_questions_and_calls() {
    let mut all = StoredDrafts::new();
    let questions = HashMap::from([
        ("a".to_string(), stored(Some("Yes"), "", false)),
        ("b".to_string(), stored(None, "  ", false)),
        ("c".to_string(), stored(None, "", true)),
    ]);
    put_stored_call(&mut all, "call", questions, 5);
    assert_eq!(all["call"].questions.len(), 2);
    assert_eq!(all["call"].updated_at, 5);

    let cleared = HashMap::from([("a".to_string(), stored(None, "", false))]);
    put_stored_call(&mut all, "call", cleared, 6);
    assert!(all.is_empty());
}

#[test]
fn stored_drafts_keep_the_most_recently_edited_calls() {
    let mut all = StoredDrafts::new();
    for i in 0..=MAX_STORED_CALLS {
        let q = HashMap::from([("a".to_string(), stored(None, "x", false))]);
        put_stored_call(&mut all, &format!("call{i}"), q, i as i64);
    }
    assert_eq!(all.len(), MAX_STORED_CALLS);
    assert!(!all.contains_key("call0"));
    assert!(all.contains_key(&format!("call{MAX_STORED_CALLS}")));
}

#[test]
fn stored_drafts_round_trip_through_json() {
    let mut all = StoredDrafts::new();
    let q = HashMap::from([("a".to_string(), stored(Some("Yes"), "why", true))]);
    put_stored_call(&mut all, "call", q, 1);
    let back: StoredDrafts = serde_json::from_value(serde_json::to_value(&all).unwrap()).unwrap();
    assert_eq!(back, all);
}
