use super::*;

#[test]
fn only_known_operations_are_counted_by_name_and_counters_start_over() {
    let collector = Collector::default();
    collector.count("rpc.error", 1.0, Some("project.list"));
    assert_eq!(collector.snapshot_and_reset()["metrics"], json!({}));

    collector.enable();
    collector.count("rpc.error", 1.0, Some("project.list"));
    collector.count("rpc.error", 1.0, Some("no.such"));
    let taken = collector.snapshot_and_reset();

    assert_eq!(taken["metrics"]["rpc.error"]["count"], 2.0);
    let named: Vec<_> = taken["operations"].as_object().unwrap().keys().collect();
    assert_eq!(named, ["rpc.error:project.list"]);
    assert_eq!(collector.snapshot_and_reset()["metrics"], json!({}));
}

#[test]
fn a_session_id_that_could_leave_the_directory_is_replaced() {
    let file = |id| session_file(Some(id), "2026-01-02T03:04:05.006Z", 7);
    assert_eq!(file("bench-1"), "performance-bench-1.jsonl");
    assert_eq!(
        file("../x"),
        "performance-20260102T030405006Z-daemon-7.jsonl"
    );
}
