use super::*;
#[test]
fn exclusive_lease_releases_on_failure_and_close_revokes_it() {
    let state = Arc::new(State::default());
    let lease = state.acquire().unwrap();
    assert!(matches!(state.acquire(), Err("Completion index is busy")));
    drop(lease);
    let lease = state.acquire().unwrap();
    lease.stage(vec![], vec![]).unwrap();
    state.close();
    assert_eq!(lease.check(), Err("Completion index is closed"));
    assert_eq!(
        lease.stage(vec![], vec![]),
        Err("Completion index is closed")
    );
    assert!(matches!(state.acquire(), Err("Completion index is closed")));
    state.dispose();
    state.dispose();
}
