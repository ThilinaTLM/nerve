use std::sync::Mutex;

use super::*;

/// Fails storage until told otherwise.
#[derive(Default)]
struct Fake {
    attempts: Mutex<Vec<Vec<String>>>,
    succeed: AtomicBool,
}

fn failure(retryable: bool, rollback: bool) -> ServerLifecycleFailure {
    ServerLifecycleFailure {
        code: "MIGRATION_FAILED".to_owned(),
        message: "broken".to_owned(),
        step: Some("0002".to_owned()),
        phase: None,
        report_path: None,
        retryable,
        discardable: None,
        rollback_available: Some(rollback),
    }
}

impl Phases for Fake {
    type Storage = ();

    fn storage(
        &self,
        discard: Vec<String>,
        _: Progress,
    ) -> BoxFuture<'_, Result<(), ServerLifecycleFailure>> {
        self.attempts.lock().unwrap().push(discard);
        let succeed = self.succeed.load(Ordering::SeqCst);
        Box::pin(async move {
            if succeed {
                Ok(())
            } else {
                Err(failure(true, true))
            }
        })
    }

    fn mount(&self, (): ()) -> BoxFuture<'_, anyhow::Result<()>> {
        Box::pin(async { Ok(()) })
    }

    fn rollback(&self) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn fatal(&self, _: anyhow::Error) {}
}

async fn settled(startup: &Startup<Fake>) -> ServerLifecycle {
    let mut changes = startup.lifecycle.subscribe();
    changes
        .wait_for(|value| {
            matches!(
                value.state,
                ServerLifecycleState::Ready | ServerLifecycleState::Failed
            )
        })
        .await
        .unwrap()
        .clone()
}

fn startup() -> Arc<Startup<Fake>> {
    Startup::new(Arc::new(Lifecycle::new("now".to_owned())), Fake::default())
}

#[tokio::test]
async fn a_failed_storage_phase_can_be_retried_with_discards() {
    let startup = startup();
    startup.start().await;
    assert_eq!(startup.lifecycle.get().state, ServerLifecycleState::Failed);

    startup.phases().succeed.store(true, Ordering::SeqCst);
    let reply = startup.clone().retry(vec!["conv_1".to_owned()]).unwrap();
    assert_eq!(reply.state, ServerLifecycleState::Starting);
    assert!(startup.clone().retry(Vec::new()).is_none());
    assert_eq!(settled(&startup).await.state, ServerLifecycleState::Ready);
    assert_eq!(startup.phases().attempts.lock().unwrap()[1], ["conv_1"]);
    assert!(startup.clone().retry(Vec::new()).is_none());
}

#[tokio::test]
async fn a_rollback_ends_in_a_final_failed_state() {
    let startup = startup();
    startup.start().await;
    let reply = startup.clone().rollback().unwrap();
    assert_eq!(reply.state, ServerLifecycleState::Upgrading);
    let end = settled(&startup).await;
    assert_eq!(end.failure.unwrap().code, "MIGRATION_ROLLED_BACK");
    assert!(startup.clone().retry(Vec::new()).is_none());
    assert!(startup.clone().rollback().is_none());
}

#[tokio::test]
async fn starts_in_the_starting_state_and_ends_ready() {
    let startup = startup();
    startup.phases().succeed.store(true, Ordering::SeqCst);
    assert_eq!(
        startup.lifecycle.get().state,
        ServerLifecycleState::Starting
    );
    startup.start().await;
    assert_eq!(startup.lifecycle.get().state, ServerLifecycleState::Ready);
}
