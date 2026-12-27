//! The seekable reads against a whole-file implementation of the same rules.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use nerve_contracts::{LaunchLogEvent, LaunchLogEventLevel, LaunchLogQuery, LaunchLogQueryMode};
use serde_json::json;

use super::super::index::{Indexes, LOG_INDEX_STRIDE};
use super::super::query::{Page, query_events};
use super::super::writer::{LogFiles, LogWriter};

fn reference(source: &[LaunchLogEvent], query: &LaunchLogQuery) -> Page {
    use LaunchLogQueryMode::{Errors, FirstFailure, Recent, SinceCursor, Warnings};
    let mode = query.mode.unwrap_or(Recent);
    let limit = query.limit.unwrap_or(100) as usize;
    let latest = source.last().map_or(0, |event| event.seq);
    let since = query.since_seq.unwrap_or(0);
    let level = |level: LaunchLogEventLevel| {
        source
            .iter()
            .filter(|event| event.level == level)
            .collect::<Vec<_>>()
    };
    let mut matching: Vec<&LaunchLogEvent> = match mode {
        SinceCursor => source.iter().filter(|event| event.seq > since).collect(),
        Errors => level(LaunchLogEventLevel::Error),
        Warnings => level(LaunchLogEventLevel::Warn),
        FirstFailure => {
            let context = query.context_lines.unwrap_or(2) as usize;
            let found = source
                .iter()
                .position(|event| event.level == LaunchLogEventLevel::Error);
            found.map_or_else(Vec::new, |at| {
                source[at.saturating_sub(context)..source.len().min(at + context + 1)]
                    .iter()
                    .collect()
            })
        }
        Recent => source.iter().collect(),
    };
    if let Some(contains) = &query.contains {
        matching.retain(|event| event.line.contains(&contains.to_lowercase()));
    }
    if query.regex.is_some() {
        matching.retain(|event| event.line.ends_with('7'));
    }
    let candidates: Vec<_> = matching
        .iter()
        .filter(|event| query.before_seq.is_none_or(|before| event.seq < before))
        .copied()
        .collect();
    let page: Vec<_> = match mode {
        SinceCursor => candidates.iter().take(limit).copied().collect(),
        FirstFailure => candidates,
        _ => candidates[candidates.len().saturating_sub(limit)..].to_vec(),
    };
    let first = page.first().map(|event| event.seq);
    let last = page.last().map(|event| event.seq);
    let before = first.is_some_and(|first| matching.iter().any(|event| event.seq < first));
    Page {
        next_cursor: if mode == SinceCursor {
            last.or(query.since_seq).unwrap_or(latest)
        } else {
            latest
        },
        first_seq: first,
        last_seq: last,
        has_more_before: before,
        has_more_after: last.is_some_and(|last| matching.iter().any(|event| event.seq > last)),
        older_before_seq: first.filter(|_| before),
        future_since_seq: last,
        original_event_count: matching.len() as u64,
        displayed_event_count: page.len() as u64,
        omitted_event_count: matching.len().saturating_sub(page.len()) as u64,
        events: page.into_iter().cloned().collect(),
    }
}

/// Sparse seqs, so that checkpoints are searched by seq and not by ordinal.
fn events(count: u64) -> Vec<LaunchLogEvent> {
    (1..=count)
        .map(|ordinal| {
            let level = if ordinal % 97 == 0 {
                "error"
            } else if ordinal % 31 == 0 {
                "warn"
            } else {
                "info"
            };
            serde_json::from_value(json!({
                "seq": ordinal * 2 - 1,
                "ts": "2026-01-01T00:00:00.000Z",
                "stream": "stdout",
                "level": level,
                "line": format!("line {ordinal}"),
            }))
            .expect("event")
        })
        .collect()
}

fn encode(rows: &[LaunchLogEvent]) -> String {
    rows.iter()
        .map(|row| format!("{}\n", serde_json::to_string(row).expect("json")))
        .collect()
}

fn page_of(indexes: &Indexes, path: &Path, query: &LaunchLogQuery) -> Page {
    let snapshot = indexes.snapshot(path).expect("snapshot");
    query_events(path, &snapshot, query).expect("query")
}

fn queries(count: u64) -> Vec<LaunchLogQuery> {
    use LaunchLogQueryMode::{Errors, FirstFailure, Recent, SinceCursor, Warnings};
    let cursors = [
        None,
        Some(0),
        Some(1),
        Some(2),
        Some(3),
        Some(511),
        Some(512),
        Some(513),
        Some(1023),
        Some(1024),
        Some(2 * count),
        Some(2 * count + 1),
        Some(9_999),
    ];
    let query = |mode: LaunchLogQueryMode, limit: u64| LaunchLogQuery {
        mode: Some(mode),
        limit: Some(limit),
        ..Default::default()
    };
    let mut all = Vec::new();
    for limit in [1, 7, 100, 500] {
        for cursor in cursors {
            all.push(LaunchLogQuery {
                before_seq: cursor,
                ..query(Recent, limit)
            });
            all.push(LaunchLogQuery {
                since_seq: cursor,
                ..query(SinceCursor, limit)
            });
        }
        all.push(query(Errors, limit));
        all.push(LaunchLogQuery {
            before_seq: Some(1500),
            ..query(Warnings, limit)
        });
        all.push(LaunchLogQuery {
            contains: Some("LINE 9".to_owned()),
            ..query(Recent, limit)
        });
        all.push(LaunchLogQuery {
            since_seq: Some(600),
            regex: Some("7$".to_owned()),
            ..query(SinceCursor, limit)
        });
        all.push(LaunchLogQuery {
            contains: Some("9".to_owned()),
            before_seq: Some(1200),
            ..query(Errors, limit)
        });
    }
    for context_lines in [0, 2, 20] {
        for contains in [None, Some("9".to_owned())] {
            all.push(LaunchLogQuery {
                context_lines: Some(context_lines),
                contains,
                ..query(FirstFailure, 100)
            });
        }
    }
    all
}

fn matches_reference(indexes: &Indexes, path: &Path, rows: &[LaunchLogEvent]) {
    for query in queries(rows.len() as u64) {
        assert_eq!(
            page_of(indexes, path, &query),
            reference(rows, &query),
            "{query:?}"
        );
    }
}

#[test]
fn matches_the_whole_file_rules_at_page_and_checkpoint_edges() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("events.jsonl");
    for count in [
        0,
        1,
        LOG_INDEX_STRIDE,
        LOG_INDEX_STRIDE + 1,
        LOG_INDEX_STRIDE * 4 + 17,
    ] {
        let rows = events(count);
        fs::write(&path, encode(&rows)).expect("write");
        matches_reference(&Indexes::default(), &path, &rows);
    }
    matches_reference(&Indexes::default(), &dir.path().join("missing"), &[]);
}

#[test]
fn ignores_a_partial_trailing_line_and_unparsable_lines() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("events.jsonl");
    let rows = events(10);
    let last = serde_json::to_string(&rows[9]).expect("json");
    let head = format!("not json\n{}{}", encode(&rows[..9]), &last[..20]);
    fs::write(&path, head).expect("write");
    let indexes = Indexes::default();
    let all = LaunchLogQuery::default();
    assert_eq!(page_of(&indexes, &path, &all), reference(&rows[..9], &all));
    let mut file = OpenOptions::new().append(true).open(&path).expect("open");
    writeln!(file, "{}", &last[20..]).expect("append");
    assert_eq!(page_of(&indexes, &path, &all), reference(&rows, &all));
}

#[test]
fn stays_current_while_the_writer_appends() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("events.jsonl");
    let indexes = Indexes::default();
    let mut writer = LogWriter::new(LogFiles {
        stdout: dir.path().join("stdout.txt"),
        stderr: dir.path().join("stderr.txt"),
        combined: None,
        events: path.clone(),
    });
    let rows = events(LOG_INDEX_STRIDE * 2 + 8);
    let (first, more) = rows.split_at(rows.len() - 3);
    for batch in first.chunks(100) {
        writer.append_events(batch, &indexes).expect("append");
    }
    // Current without a scan: the writer extended the index itself.
    let index = indexes.ensure(&path);
    let index = index.lock().expect("index");
    assert_eq!(index.count, first.len() as u64);
    assert_eq!(index.checkpoints.len(), 3);
    assert_eq!(index.bytes, fs::metadata(&path).expect("size").len());
    drop(index);
    matches_reference(&indexes, &path, first);
    writer.close();
    writer.append_events(more, &indexes).expect("reopen");
    matches_reference(&indexes, &path, &rows);
}
