use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{IngestResult, OutputQueue, OutputStream};
use crate::process::{OutputOverflow, OutputPolicy};

#[tokio::test]
async fn tracks_delivery_and_overflow() {
    let notifications = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&notifications);
    let queue = OutputQueue::new(
        OutputPolicy {
            queue_bytes: 16,
            batch_bytes: 8,
            total_bytes: Some(6),
            overflow: Some(OutputOverflow::Terminate),
        },
        move || {
            seen.fetch_add(1, Ordering::Relaxed);
        },
    );
    assert!(matches!(
        queue.ingest(OutputStream::Stdout, b"abcd".to_vec()).await,
        IngestResult::Accepted
    ));
    assert!(matches!(
        queue.ingest(OutputStream::Stderr, b"efgh".to_vec()).await,
        IngestResult::Terminate
    ));
    let drained = queue.drain(16);
    assert_eq!(drained.events.len(), 2);
    assert_eq!(drained.stats.total_observed(), 8);
    assert_eq!(drained.stats.total_delivered(), 6);
    assert_eq!(drained.stats.total_omitted(), 2);
    assert_eq!(notifications.load(Ordering::Relaxed), 1);
}
