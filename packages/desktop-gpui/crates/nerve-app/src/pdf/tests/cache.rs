use super::*;

fn key(page: usize, bucket: usize) -> Key {
    Key { page, bucket }
}

#[test]
fn evicts_least_recently_used_beyond_the_budget() {
    let mut cache = PageCache::new(250);
    cache.insert(key(0, 2), "a", 100);
    cache.insert(key(1, 2), "b", 100);
    cache.touch(key(0, 2));
    cache.insert(key(2, 2), "c", 100);
    assert_eq!(cache.bytes(), 300);
    assert_eq!(cache.evict(|_| false), vec!["b"]);
    assert_eq!(cache.bytes(), 200);
    assert!(cache.contains(key(0, 2)) && cache.contains(key(2, 2)));
}

#[test]
fn visible_pages_are_never_evicted() {
    let mut cache = PageCache::new(100);
    cache.insert(key(0, 2), "a", 100);
    cache.insert(key(1, 2), "b", 100);
    cache.insert(key(2, 2), "c", 100);
    let evicted = cache.evict(|k| k.page <= 1);
    assert_eq!(evicted, vec!["c"]);
    // Over budget, but everything left is needed.
    assert_eq!(cache.bytes(), 200);
}

#[test]
fn replacing_a_key_returns_the_old_value_and_fixes_the_size() {
    let mut cache = PageCache::new(1000);
    cache.insert(key(0, 1), "old", 300);
    assert_eq!(cache.insert(key(0, 1), "new", 100), Some("old"));
    assert_eq!(cache.bytes(), 100);
}

#[test]
fn best_bitmap_prefers_exact_then_nearest_higher_then_highest_lower() {
    let mut cache = PageCache::new(1000);
    cache.insert(key(0, 1), "low", 1);
    cache.insert(key(0, 4), "high", 1);
    cache.insert(key(0, 6), "higher", 1);
    cache.insert(key(1, 3), "other page", 1);
    assert_eq!(cache.best_for(0, 4), Some((4, &"high")));
    assert_eq!(cache.best_for(0, 3), Some((4, &"high")));
    assert_eq!(cache.best_for(0, 7), Some((6, &"higher")));
    assert_eq!(cache.best_for(2, 3), None);
    cache.clear();
    assert_eq!(cache.bytes(), 0);
}
