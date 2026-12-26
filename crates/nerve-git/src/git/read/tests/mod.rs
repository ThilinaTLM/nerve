use super::*;
use crate::git::test_support::{Fixture, admission_lock};

// Current-thread runtime: the guard only keeps other admission tests out.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn reads_check_inputs_admission_and_cancel() {
    let fixture = Fixture::new();
    fixture.commit();
    let cancel = CancellationToken::new();
    let invalid = metadata("", MetadataOptions::default(), &cancel).await;
    assert_eq!(
        invalid.err().map(|error| error.message),
        Some("Invalid Git metadata path".to_string())
    );
    {
        let _lock = admission_lock();
        let held = [project::admit(), project::admit()];
        let full = discover(fixture.path(), &cancel).await.err();
        assert!(full.is_some_and(|error| error.retryable));
        drop(held);
    }
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let error = discover(fixture.path(), &cancelled).await.err();
    assert_eq!(
        error.map(|error| error.category),
        Some(ErrorKind::Cancelled)
    );
    let info = repository_info(fixture.path()).await.expect("repository");
    assert!(!info.bare);
}

#[tokio::test(start_paused = true)]
async fn only_capacity_rejections_are_retried_until_the_deadline() {
    let cancel = CancellationToken::new();
    let mut attempts = 0;
    let capacity = || ErrorDetail::new(ErrorKind::LimitExceeded, "capacity", true);
    let value = run_scheduled(&cancel, None, |_| {
        attempts += 1;
        let result = if attempts < 3 {
            Err(capacity())
        } else {
            Ok(attempts)
        };
        std::future::ready(result)
    })
    .await;
    assert_eq!(value.ok(), Some(3));
    let busy: Result<(), _> =
        run_scheduled(&cancel, None, |_| std::future::ready(Err(capacity()))).await;
    assert!(busy.is_err_and(|error| error.message.contains("deadline exceeded")));
}
