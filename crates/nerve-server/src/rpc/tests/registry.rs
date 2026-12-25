use std::sync::atomic::{AtomicBool, Ordering};

use nerve_protocol::ports::Ctx;
use serde_json::json;
use tokio::sync::Notify;

use super::*;

#[tokio::test]
async fn a_change_finishes_after_its_caller_is_gone() {
    let running = TaskTracker::new();
    let mut registry = Registry::new(running.clone());
    let (go, done) = (Arc::new(Notify::new()), Arc::new(AtomicBool::new(false)));
    let (wait, finished) = (go.clone(), done.clone());
    registry
        .add(
            "conversation.create",
            Arc::new(move |_, _| {
                let (wait, finished) = (wait.clone(), finished.clone());
                Ok(async move {
                    wait.notified().await;
                    finished.store(true, Ordering::SeqCst);
                    Ok(json!({}))
                }
                .boxed())
            }),
        )
        .unwrap();
    let handler = detached(
        Arc::new({
            let (go, done) = (go.clone(), done.clone());
            move |_, _| {
                let (go, done) = (go.clone(), done.clone());
                Ok(async move {
                    go.notified().await;
                    done.store(true, Ordering::SeqCst);
                    Ok(json!({}))
                }
                .boxed())
            }
        }),
        running.clone(),
    );
    // The reply is dropped before it is ever awaited.
    drop(handler(Ctx::default(), None).unwrap());
    go.notify_one();
    running.close();
    running.wait().await;
    assert!(done.load(Ordering::SeqCst));
}

#[test]
fn every_gap_answers_not_implemented_and_is_listed() {
    let registry = Registry::default();
    assert_eq!(registry.missing().len(), OPERATIONS.len());
    assert!(registry.seal().unwrap().missing().is_empty());
}
