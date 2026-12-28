use super::*;

#[test]
fn a_process_started_after_the_record_did_not_write_it() {
    let record = "2026-01-01T00:00:00.000Z";
    let recorded = crate::time::epoch_ms(record).unwrap();
    assert!(!later_than_record(recorded - 5_000, record));
    assert!(!later_than_record(recorded + CLOCK_SLACK_MS, record));
    assert!(later_than_record(recorded + CLOCK_SLACK_MS + 1, record));
    assert!(!later_than_record(recorded, "not a time"));
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn reads_when_a_process_started() {
    let pid = f64::from(std::process::id());
    assert!(!started_after(pid, &crate::time::now_iso()));
    assert!(started_after(pid, "2000-01-01T00:00:00.000Z"));
}
