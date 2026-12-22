use chrono::{DateTime, Utc};

use super::seconds_remaining;

fn at(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .unwrap()
        .with_timezone(&Utc)
}

#[test]
fn a_device_code_counts_down_in_whole_seconds_and_stops_at_zero() {
    let now = at("2026-01-01T00:00:00Z");
    let left = |expires| seconds_remaining(expires, now);
    assert_eq!(left(Some("2026-01-01T00:00:09.001Z")), Some(10));
    assert_eq!(left(Some("2026-01-01T00:00:10Z")), Some(10));
    assert_eq!(left(Some("2025-12-31T23:59:00Z")), Some(0));
    assert_eq!(left(Some("soon")), None);
    assert_eq!(left(None), None);
}
