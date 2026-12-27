use super::*;

#[test]
fn elapsed_counts_seconds_then_a_stopwatch() {
    assert_eq!(format_elapsed(0.), "0s");
    assert_eq!(format_elapsed(2_400.), "2s");
    assert_eq!(format_elapsed(59_900.), "59s");
    assert_eq!(format_elapsed(60_000.), "1:00");
    assert_eq!(format_elapsed(125_000.), "2:05");
    assert_eq!(format_elapsed(59. * 60_000. + 59_000.), "59:59");
    assert_eq!(format_elapsed(3_600_000.), "1:00:00");
    assert_eq!(format_elapsed(3_725_000.), "1:02:05");
}

#[test]
fn durations_and_sizes_read_like_the_web() {
    assert_eq!(format_final_duration(840.), "840ms");
    assert_eq!(format_final_duration(4_250.), "4.3s");
    assert_eq!(format_final_duration(65_000.), "1m 05s");
    assert_eq!(format_clock(65_000.), "1:05");
    assert_eq!(format_clock(3_725_000.), "1:02:05");
    assert_eq!(format_byte_size(512.), "512 B");
    assert_eq!(format_byte_size(1536.), "1.5 KB");
}

#[test]
fn chips_keep_identity_while_numbers_change() {
    assert_eq!(Chip::new("3 lines").identity("meta:"), "meta:# lines");
    assert_eq!(Chip::new("4.5s").identity("meta:"), "meta:#s");
    assert_eq!(Chip::keyed("exit", "exit 1").identity("meta:"), "exit");
}

#[test]
fn operation_lines_show_one_line_per_target() {
    let op = |operation: &str, targets: &[&str], known: bool, count: u64| PlannedOperation {
        operation: operation.into(),
        targets: targets.iter().map(|t| t.to_string()).collect(),
        targets_known: known,
        count,
    };
    assert_eq!(
        operation_lines(&[
            op(
                "jira.comments.add",
                &["jira:issue/SCRUM-1", "jira:issue/SCRUM-2"],
                true,
                2
            ),
            op("jira.issues.get", &[], false, 3),
            op("jira.issues.update", &["jira:issue/A-1"], false, 1),
        ]),
        [
            "jira.comments.add · jira:issue/SCRUM-1",
            "jira.comments.add · jira:issue/SCRUM-2",
            "jira.issues.get ×3",
            "jira.issues.update · jira:issue/A-1",
            "jira.issues.update · other targets",
        ]
    );
}
