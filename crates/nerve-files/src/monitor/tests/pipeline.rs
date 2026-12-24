use std::time::{Duration, Instant};

use super::*;

#[test]
fn merges_causes_and_bounds_notice_paths() {
    let now = Instant::now();
    let mut pending = None;
    assert!(!merge_trigger(
        &mut pending,
        "filesystem",
        Some("a".into()),
        false,
        now,
    ));
    assert!(merge_trigger(
        &mut pending,
        "poll",
        Some("b".into()),
        false,
        now + Duration::from_millis(10),
    ));
    let notice = notice("scope".into(), 1, pending.expect("pending"), 1);
    assert_eq!(notice.causes, ["filesystem", "poll"]);
    assert_eq!(notice.paths.len(), 1);
    assert!(notice.full_refresh_required);
}
