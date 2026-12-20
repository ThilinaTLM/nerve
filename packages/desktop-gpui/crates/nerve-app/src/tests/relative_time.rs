use super::*;

const NOW: i64 = 1_700_000_000_000;

fn ago(ms: i64, style: RelativeStyle) -> String {
    let then = DateTime::from_timestamp_millis(NOW - ms)
        .unwrap()
        .to_rfc3339();
    relative_time_label(Some(&then), style, NOW)
}

const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;
const DAY: i64 = 24 * HOUR;

#[test]
fn rounds_down_to_the_largest_unit() {
    let c = RelativeStyle::Compact;
    assert_eq!(ago(59_999, c), "now");
    assert_eq!(ago(MIN, c), "1m");
    assert_eq!(ago(59 * MIN, c), "59m");
    assert_eq!(ago(14 * HOUR + 59 * MIN, c), "14h");
    assert_eq!(ago(6 * DAY, c), "6d");
    assert_eq!(ago(7 * DAY, c), "1w");
    assert_eq!(ago(34 * DAY, c), "4w");
    assert_eq!(ago(35 * DAY, c), "1mo");
    assert_eq!(ago(65 * DAY, c), "2mo");
    assert_eq!(ago(359 * DAY, c), "11mo");
    assert_eq!(ago(360 * DAY, c), "1y");
}

#[test]
fn long_style_reads_as_prose() {
    let l = RelativeStyle::Long;
    assert_eq!(ago(5_000, l), "just now");
    assert_eq!(ago(4 * DAY, l), "4d ago");
    assert_eq!(ago(14 * HOUR, l), "14h ago");
}

#[test]
fn missing_unparsable_and_future_timestamps() {
    let l = RelativeStyle::Long;
    assert_eq!(relative_time_label(None, l, NOW), "");
    assert_eq!(relative_time_label(Some("yesterday"), l, NOW), "");
    assert_eq!(ago(-HOUR, l), "just now");
}
