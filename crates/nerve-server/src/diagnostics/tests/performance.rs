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

#[test]
fn aggregates_metrics_and_resets_the_window_but_not_gauges() {
    let collector = Collector::default();
    collector.enable();
    collector.count("launch.outputBytes", 12.0, None);
    collector.duration("rpc.handler", 4.0, Some("project.list"));
    collector.duration("rpc.handler", 9.0, Some("project.list"));
    collector.count("rpc.error", 1.0, Some("unknown.user.value"));
    collector.gauge("websocket.sessions", 2.0);

    let taken = collector.snapshot_and_reset();
    let handler = &taken["metrics"]["rpc.handler"];
    assert_eq!(handler["count"], 2.0);
    assert_eq!(handler["totalDurationMs"], 13.0);
    assert_eq!(handler["maxDurationMs"], 9.0);
    assert_eq!(&taken["operations"]["rpc.handler:project.list"], handler);
    assert_eq!(
        taken["metrics"]["launch.outputBytes"],
        json!({ "count": 12.0 })
    );
    assert_eq!(taken["metrics"]["rpc.error"], json!({ "count": 1.0 }));
    assert_eq!(
        collector.snapshot_and_reset(),
        json!({ "metrics": {}, "operations": {}, "gauges": { "websocket.sessions": 2.0 } })
    );
}

#[test]
fn ignores_invalid_measurements() {
    let collector = Collector::default();
    collector.enable();
    collector.count("event.durable", -1.0, None);
    collector.duration("event.streamFlush", f64::NAN, None);
    assert_eq!(collector.snapshot_and_reset()["metrics"], json!({}));
}

struct Fixed;

#[async_trait]
impl Counts for Fixed {
    async fn counts(&self) -> Value {
        json!({ "projects": 4 })
    }
}

#[tokio::test]
async fn samples_the_process_with_its_counts_at_once() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("logs")).unwrap();
    let stop = CancellationToken::new();
    start(home.path(), Arc::new(Fixed), stop.clone());
    let mut line = String::new();
    for _ in 0..500 {
        let files = std::fs::read_dir(home.path().join("logs")).unwrap();
        for file in files {
            line = std::fs::read_to_string(file.unwrap().path()).unwrap();
        }
        if line.ends_with('\n') {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    stop.cancel();
    let record: Value = serde_json::from_str(line.lines().next().unwrap()).unwrap();
    assert_eq!(record["type"], "nerve.performance");
    assert_eq!(record["counts"], json!({ "projects": 4 }));
    for field in ["rssBytes", "uptimeMs", "eventLoopDelayMs", "activity"] {
        assert!(record.get(field).is_some(), "{field}");
    }
    assert_eq!(record.get("argv"), None);
}
