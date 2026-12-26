use super::*;

#[test]
fn a_closed_engine_reports_closed_even_while_the_lock_is_held() {
    let shared = std::sync::Arc::new(Shared {
        engine: Mutex::new(None),
        closed: AtomicBool::new(false),
    });
    let guard = shared.engine.lock().unwrap();
    // Lock held (as by a running transcription): busy until closed is set.
    let busy = shared.transcribe(&[0; 8], &AtomicBool::new(false));
    assert!(busy.unwrap_err().contains("busy"));
    shared.closed.store(true, Ordering::Release);
    let closed = shared.transcribe(&[0; 8], &AtomicBool::new(false));
    assert!(closed.unwrap_err().contains("closed"));
    drop(guard);
    assert!(
        shared
            .transcribe(&[0; 8], &AtomicBool::new(false))
            .unwrap_err()
            .contains("closed")
    );
}
