use super::*;

#[test]
fn owned_atomic_and_borrowed_flag_are_the_same_token() {
    let token = CancellationToken::default();
    token.owned_flag().store(true, Ordering::Release);
    assert!(token.is_cancelled());
    assert!(token.flag().load(Ordering::Acquire));
}

#[test]
fn cancellation_is_sticky_and_visible_across_threads() {
    let token = std::sync::Arc::new(CancellationToken::default());
    let worker = token.clone();
    std::thread::spawn(move || worker.cancel()).join().unwrap();
    assert!(token.is_cancelled());
    token.cancel();
    assert!(token.flag().load(Ordering::Relaxed));
    assert!(token.owned_flag().load(Ordering::Acquire));
}
