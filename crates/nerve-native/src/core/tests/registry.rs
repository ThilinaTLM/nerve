use super::*;

#[test]
fn removal_revokes_lookup_but_not_in_flight_ownership() {
    let registry = HandleRegistry::new();
    let id = registry.insert(Arc::new(42));
    let in_flight = registry.get(id).unwrap();
    assert_ne!(id, 0);
    assert_eq!(*registry.remove(id).unwrap(), 42);
    assert!(registry.get(id).is_none());
    assert!(registry.remove(id).is_none());
    assert_eq!(*in_flight, 42);
}

#[test]
fn wrapping_ids_skip_zero_and_live_entries() {
    let registry = HandleRegistry::new();
    assert_eq!(registry.insert(Arc::new(1)), 1);
    registry.next.store(u32::MAX, Ordering::Relaxed);
    assert_eq!(registry.insert(Arc::new(2)), u32::MAX);
    assert_eq!(registry.insert(Arc::new(3)), 2);
}
