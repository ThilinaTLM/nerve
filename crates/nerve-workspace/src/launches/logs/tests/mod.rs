use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use nerve_contracts::{
    LaunchLogEvent, LaunchLogEventLevel, LaunchLogEventStream, LaunchLogQuery, LaunchLogQueryMode,
};
use serde_json::{Value, json};

use super::*;
use crate::ports::NoCounters;

mod bundle;
mod query;

const OUT: LaunchLogEventStream = LaunchLogEventStream::Stdout;
const ERR: LaunchLogEventStream = LaunchLogEventStream::Stderr;

#[derive(Default)]
struct Published(Mutex<Vec<(String, Value)>>);

impl Notices for Published {
    fn publish(&self, kind: &str, data: Value) {
        self.publish_ephemeral(kind, data);
    }
    fn publish_ephemeral(&self, kind: &str, data: Value) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.push((kind.to_owned(), data));
    }
}

struct Fixture {
    _root: tempfile::TempDir,
    record: LaunchRecord,
    logs: LaunchLogs,
    run: LaunchLogRun,
    notices: Arc<Published>,
}

fn fixture() -> Fixture {
    let root = tempfile::tempdir().expect("temp dir");
    let dir = root.path().join("launch_1");
    let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let record: LaunchRecord = serde_json::from_value(json!({
        "id": "launch_1",
        "cwd": root.path(),
        "command": "fake command",
        "status": "running",
        "readiness": { "outcome": "none" },
        "stdoutPath": file("stdout.log"),
        "stderrPath": file("stderr.log"),
        "logsPath": file("logs.jsonl"),
        "startedAt": "2026-01-01T00:00:00.000Z",
        "updatedAt": "2026-01-01T00:00:00.000Z",
    }))
    .expect("record");
    let notices = Arc::new(Published::default());
    let logs = LaunchLogs::new(notices.clone(), Arc::new(NoCounters), true);
    let run = logs.run(&record, 0);
    Fixture {
        _root: root,
        record,
        logs,
        run,
        notices,
    }
}

fn read_events(path: &str) -> Vec<LaunchLogEvent> {
    fs::read_to_string(Path::new(path))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("event"))
        .collect()
}

fn lines(events: &[LaunchLogEvent]) -> Vec<&str> {
    events.iter().map(|event| event.line.as_str()).collect()
}

fn ranges(events: &[LaunchLogEvent]) -> Vec<(u64, u64, u64)> {
    events
        .iter()
        .filter_map(|event| event.raw.as_ref())
        .map(|raw| (raw.start, raw.end, raw.terminator_bytes))
        .collect()
}

#[tokio::test]
async fn keeps_the_streams_apart_and_publishes_each_line() {
    let f = fixture();
    let mut events = Vec::new();
    for (stream, text) in [
        (OUT, "out-"),
        (ERR, "err-"),
        (OUT, "line\n"),
        (ERR, "line\n"),
    ] {
        events.extend(f.run.capture(stream, text.into()).await.expect("capture"));
    }
    assert_eq!(lines(&events), ["out-line", "err-line"]);
    let notices = f.notices.0.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(notices.len(), 2);
    assert_eq!(
        notices[0],
        (
            "launch.output".to_owned(),
            json!({ "launchId": "launch_1", "stream": "stdout", "text": "out-line" })
        )
    );
}

#[tokio::test]
async fn flushes_the_last_fragment_once() {
    let f = fixture();
    let none = f.run.capture(OUT, b"no newline".to_vec()).await;
    assert!(none.expect("capture").is_empty());
    f.run.finish().await.expect("finish");
    f.run.finish().await.expect("finish again");
    assert_eq!(lines(&read_events(&f.record.logs_path)), ["no newline"]);
}

#[tokio::test]
async fn classifies_severity_conservatively() {
    let f = fixture();
    let out = "qa-fail:before-error\nclient-serialized error details\nERROR: synthetic failure\n\
               fatal failure\nwarning: heads up\n";
    f.run.capture(OUT, out.into()).await.expect("capture");
    let err = b"warning: stderr warning\nplain stderr\n".to_vec();
    f.run.capture(ERR, err).await.expect("capture");
    use LaunchLogEventLevel::{Error, Info, Warn};
    let levels: Vec<_> = read_events(&f.record.logs_path)
        .into_iter()
        .map(|event| event.level)
        .collect();
    assert_eq!(levels, [Info, Info, Error, Error, Warn, Warn, Error]);
    let query = LaunchLogQuery {
        mode: Some(LaunchLogQueryMode::Errors),
        ..Default::default()
    };
    let errors = f.logs.query(&f.record, query).await.expect("query");
    assert_eq!(
        lines(&errors.events),
        ["ERROR: synthetic failure", "fatal failure", "plain stderr"]
    );
}

#[tokio::test]
async fn records_exact_byte_ranges_across_split_characters() {
    let f = fixture();
    let raw = "α\r\nβ🙂\n".as_bytes();
    f.run.capture(OUT, raw[..7].to_vec()).await.expect("first");
    f.run.capture(OUT, raw[7..].to_vec()).await.expect("second");
    let events = read_events(&f.record.logs_path);
    assert_eq!(lines(&events), ["α", "β🙂"]);
    assert_eq!(ranges(&events), [(0, 4, 2), (4, 11, 1)]);
    assert_eq!(fs::read(&f.record.stdout_path).expect("stdout"), raw);
}

#[tokio::test]
async fn reopens_the_files_after_finishing() {
    let f = fixture();
    f.run
        .capture(OUT, b"one\ntwo\n".to_vec())
        .await
        .expect("one");
    f.run.finish().await.expect("finish");
    f.run
        .capture(OUT, b"three\n".to_vec())
        .await
        .expect("three");
    f.logs.close_all().await;
    let query = LaunchLogQuery {
        limit: Some(2),
        ..Default::default()
    };
    let page = f.logs.query(&f.record, query).await.expect("query");
    assert_eq!(lines(&page.events), ["two", "three"]);
    assert!(page.has_more_before);
    let latest = f.logs.latest_seq(Path::new(&f.record.logs_path)).await;
    assert_eq!(latest.expect("seq"), 3);
    assert_eq!(
        fs::read_to_string(&f.record.stdout_path).expect("stdout"),
        "one\ntwo\nthree\n"
    );
}

#[tokio::test]
async fn cuts_a_line_that_never_ends() {
    let f = fixture();
    let text = "x".repeat(MAX_BUFFERED_LOG_LINE_CHARS + 1);
    let events = f
        .run
        .capture(OUT, text.clone().into())
        .await
        .expect("capture");
    assert_eq!(lines(&events), [text.as_str()]);
    assert!(f.run.finish().await.expect("finish").is_empty());
}
