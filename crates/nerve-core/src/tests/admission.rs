//! `tool-calls/execution-admission.test.ts`.

use super::fakes::{Harness, eventually};
use nerve_contracts::ToolCallState;
use serde_json::{Value, json};

fn approve() -> Value {
    json!({ "kind": "approval", "decision": "approve" })
}

/// A conversation whose `bash` calls need an approval and are not replayed.
async fn fixture() -> (Harness, String) {
    let harness = Harness::new().await;
    let id = harness.conversation().await;
    harness.fakes.knobs().policy.insert("*".into(), "approval");
    harness.fakes.knobs().replay_safe = false;
    (harness, id)
}

fn policy(harness: &Harness, decision: &'static str) {
    harness.fakes.knobs().policy.insert("*".into(), decision);
}

async fn state(harness: &Harness, call: &str) -> Option<ToolCallState> {
    harness.call(call).await.map(|call| call.state)
}

async fn row(harness: &Harness, call: &str) -> Value {
    serde_json::to_value(harness.call(call).await).unwrap()
}

#[tokio::test]
async fn later_denial_defeats_approval_without_dispatch() {
    let (h, id) = fixture().await;
    let call = h.command(&id, "bash", "echo hello").await;
    assert_eq!(
        state(&h, &call).await,
        Some(ToolCallState::AwaitingApproval)
    );
    policy(&h, "deny");
    h.resolve(&call, "deny-after-approval", approve())
        .await
        .unwrap();
    eventually!(h.call(&call).await.is_none());
    assert_eq!(h.fakes.dispatches(), 0);
}

#[tokio::test]
async fn restart_recaptures_a_changed_target_and_requires_fresh_approval() {
    let (mut h, id) = fixture().await;
    let call = h.command(&id, "bash", "echo hello").await;
    let mut supervision = row(&h, &call).await["supervision"].clone();
    supervision["approval"] = json!({
        "toolCallId": call,
        "toolName": "bash",
        "argumentsDigest": "0".repeat(64),
        "executionTargetDigest": "0".repeat(64),
        "policyAuthorityDigest": "0".repeat(64),
    });
    h.patch_call(
        &call,
        json!({ "state": "ready", "supervision": supervision, "interaction": null }),
    )
    .await;
    h.fakes.knobs().target = 'c';
    h.restart().await;
    eventually!(state(&h, &call).await == Some(ToolCallState::AwaitingApproval));
    assert_eq!(row(&h, &call).await["supervision"]["approval"], Value::Null);
    assert_eq!(h.fakes.dispatches(), 0);
}

#[tokio::test]
async fn blocked_retry_is_never_approval_and_cancel_is_a_readable_cancellation() {
    let (h, id) = fixture().await;
    h.fakes.knobs().blocked = true;
    let call = h.command(&id, "bash", "echo hello").await;
    assert_eq!(state(&h, &call).await, Some(ToolCallState::AwaitingInput));
    assert!(h.resolve(&call, "invalid", approve()).await.is_err());
    h.resolve(
        &call,
        "retry",
        json!({ "kind": "configuration_blocked", "decision": "retry" }),
    )
    .await
    .unwrap();
    eventually!(row(&h, &call).await["interaction"]["resolutionRequestId"].is_null());
    assert_eq!(
        row(&h, &call).await["interaction"]["kind"],
        "configuration_blocked"
    );
    h.resolve(
        &call,
        "cancel",
        json!({ "kind": "configuration_blocked", "decision": "cancel" }),
    )
    .await
    .unwrap();
    eventually!(h.call(&call).await.is_none());
    assert_eq!(h.fakes.dispatches(), 0);
    let response = h.payloads(&id, "tool_call_response").await;
    assert!(
        response[0].to_string().contains("configuration is blocked"),
        "{response:?}"
    );
}

#[tokio::test]
async fn approval_grants_the_presented_binding_not_a_changed_target() {
    let (h, id) = fixture().await;
    let call = h.command(&id, "bash", "echo hello").await;
    h.fakes.knobs().target = 'c';
    h.resolve(&call, "approve-old", approve()).await.unwrap();
    eventually!(row(&h, &call).await["interaction"]["resolutionRequestId"].is_null());
    assert_eq!(
        state(&h, &call).await,
        Some(ToolCallState::AwaitingApproval)
    );
    assert_eq!(h.fakes.dispatches(), 0);
    h.resolve(&call, "approve-new", approve()).await.unwrap();
    eventually!(h.call(&call).await.is_none());
    assert_eq!(h.fakes.dispatches(), 1);
    let response = h.payloads(&id, "tool_call_response").await;
    assert_eq!(
        response[0]["supervision"]["approval"]["executionTargetDigest"],
        "c".repeat(64)
    );
}

#[tokio::test]
async fn health_recovery_retries_admission_and_still_asks_for_approval() {
    let (h, id) = fixture().await;
    h.fakes.knobs().blocked = true;
    let call = h.command(&id, "bash", "echo hello").await;
    h.fakes.knobs().blocked = false;
    h.engine.retry_configuration_blocked(None).await.unwrap();
    eventually!(state(&h, &call).await == Some(ToolCallState::AwaitingApproval));
    assert_eq!(h.fakes.dispatches(), 0);
}

#[tokio::test]
async fn execution_itself_bans_child_management_tools() {
    let (h, id) = fixture().await;
    let child = h.child(&id).await;
    for tool in [
        "ask_user",
        "plan_present",
        "subagent_prompt",
        "subagent_status",
    ] {
        h.fakes.knobs().blocked = true;
        let call = h.command(&child, "bash", "echo hello").await;
        h.patch_call(
            &call,
            json!({ "toolName": tool, "state": "ready", "interaction": null }),
        )
        .await;
        h.fakes.knobs().blocked = false;
        policy(&h, "allow");
        h.engine
            .start_calls(&[call.clone(), call.clone()])
            .await
            .unwrap();
        assert!(h.call(&call).await.is_none(), "{tool}");
    }
    assert_eq!(h.fakes.dispatches(), 0);
}

#[tokio::test]
async fn a_permission_change_affects_the_next_fresh_and_queued_execution() {
    let (h, id) = fixture().await;
    policy(&h, "allow");
    h.command(&id, "bash", "echo first").await;
    assert_eq!(h.fakes.dispatches(), 1);
    h.fakes.knobs().blocked = true;
    let queued = h.command(&id, "bash", "echo queued").await;
    h.patch_call(&queued, json!({ "state": "ready", "interaction": null }))
        .await;
    policy(&h, "deny");
    h.fakes.knobs().blocked = false;
    h.engine
        .start_calls(&[queued.clone(), queued])
        .await
        .unwrap();
    h.command(&id, "bash", "echo fresh").await;
    assert_eq!(h.fakes.dispatches(), 1);
}

#[tokio::test]
async fn publication_cannot_open_a_gap_between_policy_and_dispatch() {
    let (h, id) = fixture().await;
    policy(&h, "allow");
    // The sink runs when the running row is published, before the dispatch.
    let knobs = h.fakes.knobs.clone();
    h.fakes.on_running(move || {
        knobs.lock().unwrap().policy.insert("*".into(), "deny");
    });
    let call = h.command(&id, "bash", "echo hello").await;
    assert_eq!(h.fakes.dispatches(), 0);
    assert!(h.call(&call).await.is_none());
}

#[tokio::test]
async fn parallel_attempts_for_one_queued_call_dispatch_once() {
    let (h, id) = fixture().await;
    h.fakes.knobs().blocked = true;
    let call = h.command(&id, "bash", "echo hello").await;
    h.patch_call(&call, json!({ "state": "ready", "interaction": null }))
        .await;
    h.fakes.knobs().blocked = false;
    policy(&h, "allow");
    let twice = [call.clone(), call.clone()];
    let (first, second) = tokio::join!(
        h.engine.start_calls(&twice),
        h.engine.start_calls(std::slice::from_ref(&call))
    );
    first.unwrap();
    second.unwrap();
    assert_eq!(h.fakes.dispatches(), 1);
}

#[tokio::test]
async fn approved_running_calls_keep_their_evidence_through_restart() {
    let (mut h, id) = fixture().await;
    h.fakes.knobs().replay_safe = true;
    h.fakes.knobs().hold = true;
    let call = h.command(&id, "bash", "echo hello").await;
    h.resolve(&call, "approval-before-restart", approve())
        .await
        .unwrap();
    eventually!(h.fakes.dispatches() == 1);
    let running = row(&h, &call).await;
    assert_eq!(running["state"], "running");
    assert_eq!(
        running["interaction"]["resolutionRequestId"],
        "approval-before-restart"
    );
    assert_eq!(running["interaction"]["resolution"], approve());
    let binding = running["supervision"]["approval"].clone();
    assert!(!binding.is_null());

    let restarted = h.restart_in_background().await;
    eventually!(h.fakes.dispatches() == 2);
    let readmitted = row(&h, &call).await;
    assert_eq!(readmitted["state"], "running");
    assert_ne!(readmitted["executionClaim"], running["executionClaim"]);
    assert_eq!(
        readmitted["interaction"]["resolutionRequestId"],
        "approval-before-restart"
    );
    assert_eq!(readmitted["supervision"]["approval"], binding);
    h.fakes.finish_executions();
    restarted.await.unwrap();
    eventually!(h.call(&call).await.is_none());
    let responses = h.payloads(&id, "tool_call_response").await;
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["interactionResolution"], approve());
    assert_eq!(responses[0]["supervision"]["approval"], binding);
    // The durable receipt still deduplicates a repeated confirmation after recovery.
    h.resolve(&call, "approval-before-restart", approve())
        .await
        .unwrap();
    assert_eq!(h.fakes.dispatches(), 2);
}

#[tokio::test]
async fn other_tools_receive_the_conversation_folder_path_only() {
    let (h, id) = fixture().await;
    policy(&h, "allow");
    h.command(&id, "bash", "echo hello").await;
    h.command(&id, "quick_script", "{}").await;
    let prepared = h.fakes.knobs().prepared.clone();
    assert_eq!(prepared.len(), 2);
    for (_, folder) in prepared {
        assert_eq!(folder, h.data_dir.join("conversations").join(&id));
        assert!(!folder.join("quick-script").exists());
    }
}
