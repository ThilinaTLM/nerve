use super::*;

fn line(n: usize) -> LogLine {
    LogLine::new(n.to_string(), format!("line {n}"))
}

fn page(range: std::ops::RangeInclusive<usize>, before: Option<&str>) -> LogPage {
    let last = *range.end();
    LogPage {
        lines: range.map(line).collect(),
        before: before.map(str::to_string),
        after: last.to_string(),
        truncated: false,
    }
}

fn after(range: std::ops::RangeInclusive<usize>) -> LogAfterPage {
    LogAfterPage {
        page: page(range, None),
        more: false,
    }
}

fn keys(state: &LogState) -> Vec<String> {
    state.iter().map(|l| l.key.clone()).collect()
}

#[test]
fn loads_the_tail_and_pages_back_to_the_start() {
    let mut s = LogState::new(3, 9);
    s.replace_all(page(7..=9, Some("7")));
    assert!(s.loaded && s.following);
    assert_eq!(s.earlier_cursor(), Some("7"));
    assert!(!s.prepend(page(4..=6, Some("4"))).stopped_following);
    assert!(!s.prepend(page(1..=3, None)).stopped_following);
    assert_eq!(keys(&s), ["1", "2", "3", "4", "5", "6", "7", "8", "9"]);
    assert!(!s.has_more_before());
    assert_eq!(s.line(4).map(|l| l.text.as_str()), Some("line 5"));
    assert!(s.line(9).is_none());
}

#[test]
fn trims_the_oldest_lines_on_append_and_pages_them_back() {
    let mut s = LogState::new(3, 6);
    s.replace_all(page(1..=3, None));
    assert!(s.append(after(4..=6)));
    assert!(s.append(after(7..=9)));
    // Whole oldest segments go.
    assert_eq!(keys(&s), ["4", "5", "6", "7", "8", "9"]);
    assert!(s.following);
}

#[test]
fn trimmed_lines_stay_reachable_through_the_cursor() {
    let mut s = LogState::new(3, 6);
    s.replace_all(page(1..=3, Some("1")));
    s.append(LogAfterPage {
        page: page(4..=6, Some("4")),
        more: false,
    });
    s.append(LogAfterPage {
        page: page(7..=9, Some("7")),
        more: false,
    });
    assert_eq!(s.earlier_cursor(), Some("4"));
}

#[test]
fn small_catch_up_pages_join_the_newest_segment() {
    let mut s = LogState::new(4, 8);
    s.replace_all(page(1..=2, None));
    s.append(after(3..=3));
    s.append(after(4..=4));
    s.append(after(5..=5));
    s.append(after(6..=6));
    assert_eq!(s.len(), 6);
    assert_eq!(s.segments.len(), 2);
}

#[test]
fn paging_back_past_the_cap_stops_following() {
    let mut s = LogState::new(3, 6);
    s.replace_all(page(7..=9, Some("7")));
    assert!(!s.prepend(page(4..=6, Some("4"))).stopped_following);
    let out = s.prepend(page(1..=3, None));
    assert!(out.stopped_following);
    assert_eq!(out.added, 3);
    assert!(!s.following);
    assert_eq!(s.after_cursor, None);
    assert_eq!(keys(&s), ["1", "2", "3", "4", "5", "6"]);
    assert!(!s.has_more_before());
    // A reload follows again.
    s.replace_all(page(7..=9, Some("7")));
    assert!(s.following);
    assert_eq!(s.after_cursor.as_deref(), Some("9"));
}

#[test]
fn a_line_seen_again_replaces_the_old_one() {
    let mut s = LogState::new(3, 6);
    s.replace_all(page(1..=3, None));
    let mut grown = line(3);
    grown.text = "line 3 and more".into();
    let changed = s.append(LogAfterPage {
        page: LogPage {
            lines: vec![grown.clone(), line(4)],
            before: None,
            after: "4".into(),
            truncated: false,
        },
        more: false,
    });
    assert!(changed);
    assert_eq!(keys(&s), ["1", "2", "3", "4"]);
    assert_eq!(s.line(2), Some(&grown));
    // The same page again changes nothing.
    assert!(!s.append(after(4..=4)));
}

#[test]
fn duplicate_keys_within_a_page_keep_the_first() {
    let mut s = LogState::new(3, 6);
    s.replace_all(LogPage {
        lines: vec![line(1), LogLine::new("1", "other"), line(2)],
        ..Default::default()
    });
    assert_eq!(keys(&s), ["1", "2"]);
    assert_eq!(s.line(0).map(|l| l.text.as_str()), Some("line 1"));
}

#[test]
fn holding_back_applies_only_near_the_cap() {
    let mut s = LogState::new(3, 6);
    s.replace_all(page(1..=2, None));
    s.held = true;
    assert!(!s.must_hold_back());
    s.append(after(3..=4));
    assert!(s.must_hold_back());
    s.held = false;
    assert!(!s.must_hold_back());
}

#[test]
fn truncation_is_sticky() {
    let mut s = LogState::new(3, 6);
    s.replace_all(LogPage {
        truncated: true,
        ..page(1..=2, None)
    });
    assert!(s.truncated);
    s.append(after(3..=3));
    assert!(s.truncated);
}

#[test]
fn errors_are_stderr_or_error_level() {
    let mut l = LogLine::new("1", "x");
    assert!(!l.is_error());
    l.stream = Some(LogStream::Stderr);
    assert!(l.is_error());
    l.stream = None;
    l.level = Some(LogLevel::Error);
    assert!(l.is_error());
}
