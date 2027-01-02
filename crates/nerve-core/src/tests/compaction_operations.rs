//! `runtime/compaction-operations.test.ts`.

use super::fakes::Harness;
use crate::change::Change;
use nerve_contracts::{
    CompactionOperation, CompactionOperationReason as Reason, CompactionOperationStatus as Status,
};
use std::time::Duration;

const ID: &str = "conversation";

fn published(h: &Harness) -> Vec<CompactionOperation> {
    h.fakes
        .changes
        .lock()
        .unwrap()
        .iter()
        .filter_map(|change| match change {
            Change::CompactionChanged { compaction, .. } => Some(compaction.clone()),
            _ => None,
        })
        .collect()
}

fn current(h: &Harness) -> CompactionOperation {
    h.engine.compaction(ID).unwrap()
}

/// Longer than the delay that coalesces progress notices.
async fn flushed() {
    tokio::time::sleep(Duration::from_millis(100)).await;
}

fn head() -> Option<String> {
    Some("head".into())
}

#[tokio::test]
async fn snapshots_update_at_once_and_notices_coalesce() {
    let h = Harness::new().await;
    let e = &h.engine;
    let first = e
        .start_compaction(ID, Reason::Manual, head(), None)
        .unwrap();
    e.compaction_progress(ID, &first.id, 1, "first draft");
    e.compaction_progress(ID, &first.id, 1, "first draft growing");
    assert_eq!(published(&h).len(), 1);
    let snapshot = current(&h);
    assert_eq!(snapshot.summary_preview, "first draft growing");
    assert!(snapshot.revision > first.revision);
    e.compaction_progress(ID, &first.id, 2, "repair");
    e.compaction_progress(ID, &first.id, 1, "late old attempt");
    assert_eq!(current(&h).summary_preview, "repair");
    flushed().await;
    let changes = published(&h);
    assert_eq!(changes.len(), 2);
    assert_eq!(serde_json::to_value(&changes[1].attempt).unwrap(), 2);
    assert_eq!(changes[1].summary_preview, "repair");
    e.delete_compaction(ID);
}

#[tokio::test]
async fn a_stop_fences_chunks_and_a_commit_wins_the_race() {
    let h = Harness::new().await;
    let e = &h.engine;
    let execution = Some("execution".to_owned());
    let first = e
        .start_compaction(ID, Reason::Overflow, head(), execution.clone())
        .unwrap();
    assert!(e.assert_compaction_idle(ID).is_err());
    let again = e.start_compaction(ID, Reason::Manual, head(), None);
    assert!(again.unwrap_err().message.contains("compacting"));
    e.compaction_progress(ID, &first.id, 1, "draft");
    e.stopping_compaction(ID, &first.id);
    e.compaction_progress(ID, &first.id, 2, "late");
    assert_eq!(current(&h).summary_preview, "draft");
    assert!(e.assert_compaction_idle(ID).is_err());
    e.settle_compaction(ID, &first.id, Status::Completed, Some("committed"));
    e.stopping_compaction(ID, &first.id);
    e.settle_compaction(ID, &first.id, Status::Cancelled, None);
    e.compaction_progress(ID, &first.id, 2, "late again");
    let completed = current(&h);
    assert_eq!(completed.status, Status::Completed);
    assert_eq!(completed.event_id.as_ref(), Some(&first.id));
    assert_eq!(completed.summary_preview, "committed");
    assert_eq!(
        serde_json::to_value(&completed).unwrap()["executionId"],
        "execution"
    );
    e.assert_compaction_idle(ID).unwrap();
    let count = published(&h).len();
    flushed().await;
    assert_eq!(published(&h).len(), count);
    let next = e.start_compaction(ID, Reason::Manual, None, None).unwrap();
    assert!(next.revision > completed.revision);
    assert_ne!(next.id, first.id);
    e.compaction_progress(ID, &first.id, 2, "previous worker");
    assert_eq!(current(&h).summary_preview, "");
    e.settle_compaction(ID, &next.id, Status::Cancelled, None);
    assert_eq!(current(&h).status, Status::Cancelled);
}

#[tokio::test]
async fn draft_tails_are_bounded_and_failures_stay_until_replaced() {
    let h = Harness::new().await;
    let e = &h.engine;
    let operation = e
        .start_compaction(ID, Reason::Threshold, None, None)
        .unwrap();
    let long = format!("prefix{}", "x".repeat(65_536));
    e.compaction_progress(ID, &operation.id, 2, &long);
    let message = Some("Provider failed");
    e.settle_compaction(ID, &operation.id, Status::Failed, message);
    let failed = current(&h);
    assert_eq!(failed.summary_preview, "x".repeat(65_536));
    assert_eq!(failed.error_message.as_deref(), message);
    assert_eq!(failed.status, Status::Failed);
    assert!(failed.ended_at.is_some());
    e.compaction_progress(ID, &operation.id, 2, "late");
    assert_eq!(current(&h), failed);
    e.delete_compaction(ID);
    assert!(e.compaction(ID).is_none());
    let replacement = e.start_compaction(ID, Reason::Manual, None, None).unwrap();
    assert!(replacement.revision > failed.revision);
    e.delete_compaction(ID);
}

#[tokio::test]
async fn requests_coalesce_and_beginning_keeps_the_identity() {
    let h = Harness::new().await;
    let e = &h.engine;
    e.queue_compaction(ID, 4, Some("old-head".into()));
    let pending = e.pending_compaction(ID).unwrap();
    assert_eq!(pending.input_sequence, Some(4));
    assert_eq!(pending.status, Status::Queued);
    e.assert_compaction_idle(ID).unwrap();
    e.queue_compaction(ID, 9, Some("ignored".into()));
    assert_eq!(e.pending_compaction(ID), Some(pending.clone()));
    tokio::time::sleep(Duration::from_millis(5)).await;
    let execution = Some("execution".to_owned());
    let running = e
        .begin_compaction(ID, &pending.id, execution, Some("new-head".into()))
        .unwrap();
    assert_eq!(running.id, pending.id);
    assert_eq!(running.input_sequence, None);
    assert_ne!(running.started_at, pending.started_at);
    let value = serde_json::to_value(&running).unwrap();
    assert_eq!(value["headEventId"], "new-head");
    assert_eq!(value["executionId"], "execution");
    assert!(e.pending_compaction(ID).is_none());
    e.queue_compaction(ID, 10, None);
    assert_eq!(current(&h), running);
    e.cancel_queued_compaction(ID);
    assert_eq!(current(&h), running);
    e.stopping_compaction(ID, &running.id);
    let stopping = current(&h);
    e.queue_compaction(ID, 11, None);
    assert_eq!(current(&h), stopping);
    e.settle_compaction(ID, &running.id, Status::Cancelled, None);
    assert!(e.pending_compaction(ID).is_none());
}

#[tokio::test]
async fn cancellation_and_takeover_clear_the_queue_position() {
    let h = Harness::new().await;
    let e = &h.engine;
    e.queue_compaction(ID, 4, head());
    e.cancel_queued_compaction(ID);
    assert_eq!(current(&h).status, Status::Cancelled);
    assert!(current(&h).ended_at.is_some());
    assert!(e.pending_compaction(ID).is_none());
    e.queue_compaction(ID, 8, head());
    let queued = current(&h);
    let execution = Some("execution".to_owned());
    let automatic = e
        .start_compaction(ID, Reason::Threshold, Some("new".into()), execution)
        .unwrap();
    assert_eq!(automatic.id, queued.id);
    assert_eq!(automatic.reason, Reason::Threshold);
    assert_eq!(automatic.status, Status::Running);
    assert!(e.pending_compaction(ID).is_none());
    let message = Some("failure");
    e.settle_compaction(ID, &automatic.id, Status::Failed, message);
    assert!(e.pending_compaction(ID).is_none());
    e.queue_compaction(ID, 12, None);
    e.delete_compaction(ID);
    assert!(e.pending_compaction(ID).is_none());
    e.queue_compaction(ID, 16, None);
    assert_eq!(e.compaction_place(ID), Some(16));
}
