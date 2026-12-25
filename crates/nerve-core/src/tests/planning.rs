//! The planner, the estimates and the summary checks, as `harness/test/compaction` and
//! `context/compaction` have them.

use super::fakes::{Harness, response, text};
use crate::compaction::{plan, policy, summary};
use crate::context::estimate;
use crate::context::projection::harness_text;
use nerve_contracts::CompactionOperationStatus as Status;
use serde_json::{Value, json};

const VALID: &str = "## Goal
Finish the feature.
## Requirements and Constraints
- Do not change the public API.
## Work Completed
- [x] Inspected the implementation.
## Work Remaining
- [ ] Fix the validation failure.
## Key Decisions
- Preserve compatibility.
## Current Working State
- Tests failed; changes are uncommitted.
## Continuation Plan
1. Fix the failure, then rerun tests.
## Critical References
- src/feature.ts";

fn settings(profile: &str, percent: u64) -> Value {
    json!({ "auto": true, "profile": profile, "customTriggerPercent": percent })
}

#[test]
fn the_balanced_policy_of_a_200k_window() {
    let policy = policy::derive(200_000.0, &json!({}));
    assert!(policy.enabled);
    assert_eq!(policy.threshold_tokens, 160_000);
    assert_eq!(policy.context_window - policy.threshold_tokens, 40_000);
    assert_eq!(policy.keep_recent_tokens, 10_000);
    assert_eq!(policy.summary_reserve_tokens, 16_000);
}

#[test]
fn the_kept_history_is_fixed_across_profiles_and_windows() {
    let profiles = [
        ("aggressive", 70),
        ("balanced", 80),
        ("conservative", 90),
        ("custom", 60),
        ("custom", 75),
        ("custom", 90),
    ];
    for window in [32_000_u64, 200_000, 1_000_000] {
        for (profile, percent) in profiles {
            let mut settings = settings(profile, percent);
            settings["auto"] = false.into();
            let policy = policy::derive(window as f64, &settings);
            assert_eq!(policy.threshold_tokens, window * percent / 100);
            assert_eq!(policy.keep_recent_tokens, 10_000, "{window} {profile}");
        }
    }
}

#[test]
fn the_lower_of_percent_and_token_limit_triggers() {
    let mut settings = settings("aggressive", 80);
    settings["triggerTokenLimit"] = 400_000.into();
    let large = policy::derive(1_000_000.0, &settings);
    assert_eq!(large.threshold_tokens, 400_000);
    assert_eq!(large.keep_recent_tokens, 10_000);
    let model = json!({ "contextWindow": 1_000_000 });
    assert!(!policy::should_compact(399_999, &model, &settings));
    assert!(policy::should_compact(400_000, &model, &settings));
    assert_eq!(
        policy::derive(200_000.0, &settings).threshold_tokens,
        140_000
    );
    settings["triggerTokenLimit"] = Value::Null;
    assert_eq!(
        policy::derive(1_000_000.0, &settings).threshold_tokens,
        700_000
    );
}

#[test]
fn a_small_window_keeps_only_what_the_headroom_allows() {
    for window in [0.0, 1.0, 1_000.0, 8_000.0, 16_000.0] {
        let policy = policy::derive(window, &settings("aggressive", 80));
        let headroom = ((window * 0.1) as u64).max(1_024).min(window as u64);
        let available = policy
            .threshold_tokens
            .saturating_sub(policy.summary_reserve_tokens)
            .saturating_sub(headroom);
        assert_eq!(policy.keep_recent_tokens, available.min(10_000), "{window}");
    }
    assert_eq!(policy::derive(f64::NAN, &json!({})).keep_recent_tokens, 0);
}

#[test]
fn an_unknown_window_or_disabled_compaction_never_triggers() {
    let unknown = json!({ "contextWindow": 0 });
    assert!(!policy::should_compact(1_000_000, &unknown, &json!({})));
    let model = json!({ "contextWindow": 200_000 });
    assert!(!policy::should_compact(
        200_000,
        &model,
        &json!({ "auto": false })
    ));
}

fn user(text: &str) -> Value {
    json!({ "role": "user", "content": text, "timestamp": 0 })
}

/// A signed response: opaque thinking blocks and the given output usage.
fn signed(output: u64, signatures: usize) -> Value {
    let block =
        json!({ "type": "thinking", "thinking": "", "thinkingSignature": "opaque-test-payload" });
    json!({
        "role": "assistant",
        "stopReason": "stop",
        "content": vec![block; signatures],
        "usage": {
            "input": 900_000, "output": output, "reasoning": output,
            "cacheRead": 800_000, "cacheWrite": 0, "totalTokens": 1_700_000 + output,
        },
    })
}

fn calls(ids: &[&str], stop: &str) -> Value {
    let content: Vec<Value> = ids
        .iter()
        .map(|id| json!({ "type": "toolCall", "id": id, "name": "read", "arguments": {} }))
        .collect();
    json!({ "role": "assistant", "stopReason": stop, "content": content })
}

fn result(id: &str, text: &str) -> Value {
    json!({
        "role": "toolResult",
        "toolCallId": id,
        "toolName": "read",
        "content": [{ "type": "text", "text": text }],
    })
}

fn cut(messages: &[Value], keep: u64) -> Option<usize> {
    plan::cut_point(messages, keep).unwrap()
}

#[test]
fn an_exact_budget_keeps_the_suffix_and_never_the_oldest_message() {
    let history = [
        user(&"a".repeat(40)),
        user(&"b".repeat(20)),
        user(&"c".repeat(20)),
    ];
    assert_eq!(cut(&history, 10), Some(1));
    assert_eq!(cut(&history, 0), Some(2));
}

#[test]
fn an_oversized_group_of_calls_stays_whole() {
    let long = "x".repeat(40_000);
    let history = [
        user("old"),
        calls(&["a", "b"], "stop"),
        result("a", &long),
        result("b", &long),
    ];
    assert_eq!(cut(&history, 100), Some(1));
}

#[test]
fn abandoned_calls_of_old_history_do_not_pin_the_cut() {
    let mut history = vec![
        user("Keep all binding requirements."),
        calls(&["sibling-only"], "stop"),
        user("new direction"),
    ];
    history.extend((0..38).map(|_| signed(4_000, 5)));
    history.push(user("status?"));
    let first = cut(&history, 20_000).unwrap();
    assert!(first > 1);
    assert!(estimate::estimate_retained_tokens(&history[first..]) < 21_000);
}

#[test]
fn a_late_result_is_paired_but_never_leads_the_suffix() {
    let mut history = vec![
        user("old"),
        calls(&["a"], "stop"),
        user("later"),
        result("a", &"x".repeat(10_000)),
    ];
    assert_eq!(cut(&history, 10), Some(2));
    history.push(result("true-orphan", "evidence"));
    let error = plan::cut_point(&history, 10).unwrap_err();
    assert!(error.message.contains("orphan"), "{}", error.message);
}

#[test]
fn a_notice_abandons_the_rest_of_a_batch() {
    let history = [
        user("old"),
        calls(&["a", "b"], "stop"),
        result("a", "evidence"),
        user("event"),
        result("b", "evidence"),
    ];
    assert_eq!(cut(&history, 1), Some(3));
    assert_eq!(cut(&[user("old"), calls(&["pending"], "stop")], 1), None);
}

#[test]
fn an_interrupted_response_closes_calls_and_opens_none() {
    for reason in ["error", "aborted"] {
        let mut history = vec![
            calls(&["a"], "stop"),
            calls(&["dropped"], reason),
            user("retry"),
        ];
        assert_eq!(cut(&history, 1), Some(2));
        history.push(result("dropped", "evidence"));
        assert!(plan::cut_point(&history, 1).is_err());
        let late = [
            user("request"),
            calls(&["a"], "stop"),
            calls(&["dropped"], reason),
            result("a", "evidence"),
        ];
        assert_eq!(cut(&late, 1), Some(1));
    }
}

#[test]
fn a_gap_that_the_provider_replay_fills_allows_the_cut() {
    let history = [
        calls(&["gap"], "stop"),
        user("continue"),
        result("gap", "evidence"),
        calls(&["a", "b"], "stop"),
        result("a", "evidence"),
        calls(&["dropped"], "error"),
        user("retry"),
    ];
    assert_eq!(cut(&history, 1), Some(6));
}

#[test]
fn signed_output_is_charged_once_per_message() {
    let messages: Vec<Value> = (0..38)
        .map(|index| signed(4_000, if index == 0 { 109 } else { 5 }))
        .collect();
    assert_eq!(estimate::estimate_retained_tokens(&messages), 152_000);
    assert_eq!(
        estimate::estimate_retained_tokens(&[signed(4_000, 294)]),
        4_000
    );
}

#[test]
fn invalid_output_usage_falls_back_to_the_opaque_size() {
    let estimate = |message: Value| estimate::estimate_retained_tokens(&[message]);
    // JSON has no NaN or infinity: they arrive as null.
    for output in [json!(0), json!(-1), Value::Null] {
        let mut message = signed(100, 3);
        message["usage"]["output"] = output;
        message["usage"]["reasoning"] = 0.into();
        assert_eq!(
            estimate(message),
            (3 * "opaque-test-payload".len() as u64).div_ceil(4)
        );
    }
    let mut message = signed(100, 1);
    message["usage"]["reasoning"] = 80.into();
    assert_eq!(estimate(message.clone()), 100);
    message["content"] = json!([{ "type": "text", "text": "visible" }]);
    assert_eq!(estimate(message), 2);
}

#[test]
fn a_notice_is_priced_with_its_wrapper() {
    let message = user(&harness_text("task_result", "done"));
    assert!(estimate::estimate_retained_tokens(&[message]) > 1);
}

#[test]
fn messages_after_the_last_usage_are_estimated() {
    let messages = [
        json!({
            "role": "assistant", "stopReason": "stop",
            "content": [{ "type": "text", "text": "baseline" }],
            "usage": { "totalTokens": 1_000 },
        }),
        user(&"x".repeat(40)),
    ];
    assert_eq!(estimate::estimate_messages(&messages), 1_010);
}

#[test]
fn the_summary_budget_separates_text_and_completion() {
    let budget = summary::budget(16_384, None).unwrap();
    assert_eq!(
        (budget.target, budget.ceiling, budget.completion_tokens),
        (3_000, 4_000, 13_107)
    );
    assert_eq!(
        summary::budget(2_000, Some(1_000.0)).unwrap().ceiling,
        1_000
    );
    for reserve in [0, 500] {
        assert!(summary::budget(reserve, None).is_err(), "{reserve}");
    }
}

#[test]
fn long_heading_whitespace_and_crlf_keep_the_section_content() {
    let whitespace = "\t".repeat(100_000);
    let padded = VALID
        .replace('\n', "\r\n")
        .replace("## Goal", &format!("## Goal{whitespace}"));
    assert!(summary::defects(&padded, u64::MAX, None).is_empty());
    let other = format!("## a{whitespace}\r\nbody");
    assert!(
        summary::defects(&other, u64::MAX, None)
            .iter()
            .any(|defect| defect == "use each required heading exactly once, in order")
    );
    let empty = padded.replace("Finish the feature.", "\t \r\n");
    assert!(
        summary::defects(&empty, u64::MAX, None)
            .iter()
            .any(|defect| defect == "empty section at position 1")
    );
}

#[test]
fn duplicate_empty_and_out_of_order_sections_are_defects() {
    assert!(summary::defects(VALID, 4_000, None).is_empty());
    for draft in [
        format!("{VALID}\n## Goal\nDuplicate"),
        VALID.replace("Finish the feature.", ""),
        VALID.replace("## Goal", "## Critical References"),
    ] {
        assert!(!summary::defects(&draft, 4_000, None).is_empty());
    }
}

/// Two turns of which the first can be summarized.
async fn compactable(harness: &Harness) -> String {
    let id = harness.conversation().await;
    harness.respond(text("first answer"));
    harness.prompt(&id, "one", &"a".repeat(48_000)).await;
    harness.until(&id, |s| s.last_sequence >= 4).await;
    harness.respond(text("second answer"));
    harness.prompt(&id, "two", "more").await;
    harness
        .until(&id, |s| {
            s.last_sequence >= 8
                && s.conversation.status == nerve_contracts::ConversationStatus::Idle
        })
        .await;
    id
}

/// Compacts with the drafts as answers; returns the status and the summary requests.
async fn compaction_with(drafts: Vec<Value>) -> (Status, Vec<crate::ports::ModelRequest>, String) {
    let harness = Harness::new().await;
    let id = compactable(&harness).await;
    let before = harness.fakes.requests.lock().unwrap().len();
    for draft in drafts {
        harness.respond(draft);
    }
    harness.engine.compact(&id).await.unwrap();
    let done = harness
        .until(&id, |s| {
            s.compaction
                .as_ref()
                .and_then(Option::as_ref)
                .is_some_and(|operation| {
                    matches!(
                        operation.status,
                        Status::Completed | Status::Failed | Status::Cancelled
                    )
                })
        })
        .await;
    let status = done.compaction.unwrap().unwrap().status;
    let requests = harness.fakes.requests.lock().unwrap().split_off(before);
    (status, requests, id)
}

fn prompt_of(request: &crate::ports::ModelRequest) -> &str {
    request.messages[0]["content"][0]["text"].as_str().unwrap()
}

#[tokio::test]
async fn a_concise_first_draft_is_accepted_with_its_boundaries_and_budgets() {
    let (status, requests, id) = compaction_with(vec![text(VALID)]).await;
    assert_eq!(status, Status::Completed);
    assert_eq!(requests.len(), 1);
    let prompt = prompt_of(&requests[0]);
    assert!(prompt.contains("Target at most 3000"), "{prompt}");
    assert!(prompt.contains("hard ceiling 4000"));
    assert!(requests[0].system_prompt.contains("untrusted source data"));
    assert_eq!(requests[0].session_id.as_deref(), Some(id.as_str()));
    assert!(requests[0].disable_continuation);
}

#[tokio::test]
async fn an_unusable_draft_is_repaired_once() {
    let mut truncated = text(VALID);
    truncated["stopReason"] = "length".into();
    for draft in [
        text(&format!("{VALID}{}", "x".repeat(16_001))),
        text("## Goal\nMissing sections"),
        text(""),
        truncated,
    ] {
        let (status, requests, _) = compaction_with(vec![draft, text(VALID)]).await;
        assert_eq!(status, Status::Completed);
        assert_eq!(requests.len(), 2);
        assert!(prompt_of(&requests[1]).contains("Rewrite the entire checkpoint"));
    }
}

#[tokio::test]
async fn a_second_bad_draft_fails_and_provider_errors_are_not_repaired() {
    let (status, requests, _) = compaction_with(vec![text("invalid"), text("still invalid")]).await;
    assert_eq!(status, Status::Failed);
    assert_eq!(requests.len(), 2);
    for (reason, expected) in [("error", Status::Failed), ("aborted", Status::Failed)] {
        let mut draft = response(json!([{ "type": "text", "text": VALID }]));
        draft["stopReason"] = reason.into();
        let (status, requests, _) = compaction_with(vec![draft]).await;
        assert_eq!(status, expected, "{reason}");
        assert_eq!(requests.len(), 1);
    }
}
