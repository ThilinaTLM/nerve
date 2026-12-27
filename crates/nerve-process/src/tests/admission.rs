use super::*;

#[test]
fn permits_bound_concurrent_admission_and_release_on_drop() {
    let active = AtomicUsize::new(0);
    let first = ActivePermit::acquire(&active, 1).unwrap();
    assert!(ActivePermit::acquire(&active, 1).is_none());
    drop(first);
    assert!(ActivePermit::acquire(&active, 1).is_some());
    assert_eq!(active.load(Ordering::Acquire), 0);
}
