use serde_json::json;

use super::*;
use crate::logs::entry;

fn record(seq: u64, message: &str) -> ApplicationLogRecord {
    serde_json::from_value(json!({
        "seq": seq, "id": format!("log_{seq}"), "ts": "2026-01-01T00:00:00.000Z",
        "level": "info", "source": "web", "component": "files", "message": message,
        "context": {"repoDir": "/r", "status": "ok", "nested": {"a": 1}},
    }))
    .unwrap()
}

fn page(seqs: &[u64], more: bool) -> ApplicationLogQueryResponse {
    ApplicationLogQueryResponse {
        logs: seqs.iter().map(|s| record(*s, "m")).collect(),
        next_cursor: 0,
        has_more_before: more,
    }
}

#[test]
fn pages_are_kept_newest_first_and_stale_replies_dropped() {
    let mut model = LogsModel::default();
    let (stale, _) = model.start_refresh();
    let (current, _) = model.start_refresh();
    model.finish_refresh(stale, Ok(page(&[9], false)));
    assert!(model.rows.is_empty() && model.loading);
    model.finish_refresh(current, Ok(page(&[3, 4], true)));
    let (generation, query) = model.start_earlier().unwrap();
    assert_eq!(query.before_seq, Some(3));
    assert!(model.start_earlier().is_none());
    model.finish_earlier(generation, Ok(page(&[2, 3], false)));
    let seqs: Vec<u64> = model.rows.iter().map(|r| r.seq).collect();
    assert_eq!(seqs, [4, 3, 2]);
    assert!(!model.has_more_before);
}

#[test]
fn a_row_summarises_short_values_the_message_does_not_say() {
    let log = record(1, "status ok");
    let shown = entry::summary_attributes(&log);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].label, "repo dir");
    assert!(
        entry::format(&log).starts_with("2026-01-01T00:00:00.000Z INFO web/files status ok\n  ")
    );
}
