//! `tool-calls/plan-review-result.test.ts` and the stored payload of
//! `tool-result.service.test.ts`.

use super::*;

fn review(decision: Option<&str>, tool: &str) -> ToolCall {
    let mut resolution = json!({
        "kind": "plan_review",
        "decision": decision,
        "feedback": "Review feedback",
    });
    if decision == Some("approve") {
        resolution["confirmation"] = json!({
            "targetProfile": { "name": "implementation", "digest": "0".repeat(64) },
            "expectedRevision": 0,
            "expectedDigest": "missing",
            "transitionId": "transition",
        });
    }
    let mut interaction = json!({ "kind": "plan_review", "request": {
        "targetProfile": { "name": "implementation", "digest": "0".repeat(64) },
        "expectedRevision": 0,
        "expectedDigest": "missing",
        "assetId": "asset_1",
        "path": "/snapshot/plan.md",
        "title": "Plan",
        "content": "# Reviewed snapshot\nImplement this approach.",
    } });
    if decision.is_some() {
        interaction["resolution"] = resolution;
        interaction["resolutionRequestId"] = "request".into();
    }
    serde_json::from_value(json!({
        "id": "tool_1",
        "conversationId": "conv_1",
        "turnId": "turn_1",
        "providerCallId": "provider_1",
        "assistantEventId": "event_1",
        "contentIndex": 0,
        "origin": "model",
        "toolName": tool,
        "arguments": { "file_path": "/plans/original.md" },
        "state": "running",
        "supervision": null,
        "executionClaim": null,
        "updatedAt": "2026-11-03T00:00:00Z",
        "interaction": interaction,
    }))
    .unwrap()
}

#[test]
fn implementation_input_references_the_reviewed_file_without_the_plan() {
    let call = review(Some("approve"), "plan_present");
    let input = plan_implementation(&call).unwrap().unwrap();
    let input = serde_json::to_value(input).unwrap();
    assert_eq!(
        input["text"],
        "The user has accepted the plan. Please implement it.\n\n\
         Plan file: /snapshot/plan.md\n\nApproval feedback:\nReview feedback"
    );
    assert_eq!(input["source"], "user");
    assert_eq!(input["conversationId"], "conv_1");
    let again = plan_implementation(&call).unwrap().unwrap();
    assert_eq!(serde_json::to_value(again).unwrap(), input);

    let mut without = serde_json::to_value(&call).unwrap();
    without["interaction"]["resolution"]
        .as_object_mut()
        .unwrap()
        .remove("feedback");
    let without = serde_json::from_value(without).unwrap();
    let input = serde_json::to_value(plan_implementation(&without).unwrap()).unwrap();
    assert!(
        input["text"]
            .as_str()
            .unwrap()
            .ends_with("Plan file: /snapshot/plan.md")
    );
}

#[test]
fn implementation_input_is_only_for_approved_plan_reviews() {
    for call in [
        review(Some("reject"), "plan_present"),
        review(Some("approve"), "ask_user"),
        review(None, "plan_present"),
    ] {
        assert!(plan_implementation(&call).unwrap().is_none());
    }
}

#[test]
fn both_decisions_keep_the_reviewed_snapshot_in_the_display_result() {
    for (decision, status) in [("approve", "accepted"), ("reject", "changes_requested")] {
        let call = review(Some(decision), "plan_present");
        let result = json!({ "content": "x", "details": { "decision": decision } });
        let display = review_display_result(&call, "completed", &result).unwrap();
        let review = &display["details"]["review"];
        assert_eq!(
            review["content"],
            "# Reviewed snapshot\nImplement this approach."
        );
        assert_eq!(review["status"], status);
        assert_eq!(review["planPath"], "/snapshot/plan.md");
        assert_eq!(review["feedback"], "Review feedback");
        assert_eq!(result["details"], json!({ "decision": decision }));
    }
}

#[test]
fn other_outcomes_pending_reviews_and_other_tools_are_not_resolved_plans() {
    let result = json!({ "content": "Stopped" });
    let same = |call: &ToolCall, outcome: &str| {
        assert_eq!(
            review_display_result(call, outcome, &result).unwrap(),
            result
        );
    };
    for outcome in ["cancelled", "failed", "denied", "indeterminate"] {
        same(&review(Some("approve"), "plan_present"), outcome);
    }
    same(&review(Some("approve"), "ask_user"), "completed");
    same(&review(None, "plan_present"), "completed");
}

#[test]
fn stored_payloads_keep_text_once() {
    let text = "line 1\nline 2";
    let stored = without_redundant_text(json!({
        "content": text,
        "contentBlocks": [{ "type": "text", "text": text }],
    }));
    assert_eq!(stored, json!({ "content": text }));
    let stored = without_redundant_text(json!({
        "stdout": "out", "stderr": "err", "content": "outerr",
    }));
    assert_eq!(stored, json!({ "content": "outerr" }));
    let blocks = json!([{ "type": "text", "text": "a" }, { "type": "text", "text": "extra" }]);
    let stored = without_redundant_text(json!({ "content": "a", "contentBlocks": blocks }));
    assert_eq!(stored["contentBlocks"], blocks);
}
