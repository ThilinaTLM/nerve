//! Runs a long native call on a blocking thread. Cancelling the token sets the
//! call's flag; the call is always awaited, so it never outlives its owner unseen.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio_util::sync::CancellationToken;

/// Sets the flag when dropped, so abandoned work stops at its next check.
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// `panicked` is the error a panic inside `work` turns into.
pub(crate) async fn run<T: Send + 'static>(
    token: &CancellationToken,
    panicked: &'static str,
    work: impl FnOnce(&AtomicBool) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let flag = Arc::new(AtomicBool::new(token.is_cancelled()));
    let _stop = StopOnDrop(Arc::clone(&flag));
    let mut task = tokio::task::spawn_blocking({
        let flag = Arc::clone(&flag);
        move || work(&flag)
    });
    let joined = tokio::select! {
        joined = &mut task => joined,
        () = token.cancelled() => {
            flag.store(true, Ordering::Release);
            task.await
        }
    };
    joined.map_err(|_| panicked.to_string())?
}
