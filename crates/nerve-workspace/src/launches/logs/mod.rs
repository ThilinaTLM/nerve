//! The logs of launches: exact stream files, an events file with one classified line
//! each, and seekable queries over it.

mod bundle;
mod index;
mod query;
mod writer;

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, Weak};
use std::time::Instant;

use nerve_compat::{date, text, utf16};
use nerve_contracts::{
    LaunchLogEvent, LaunchLogEventLevel, LaunchLogEventRaw, LaunchLogEventRawFidelity,
    LaunchLogEventStream, LaunchLogQuery, LaunchLogQueryMode, LaunchLogsResult,
    LaunchLogsResultStreamArtifacts, LaunchLogsResultStreamArtifactsFidelity, LaunchRecord,
};
use regex::Regex;
use serde_json::json;

pub use bundle::{LogBundlePaths, LogBundleStore};
pub use writer::LogFiles;

use crate::ServiceError;
use crate::ports::{Counters, Notices};
use index::Indexes;
use writer::LogWriter;

/// A line without a newline is cut into an event past this many UTF-16 units.
pub const MAX_BUFFERED_LOG_LINE_CHARS: usize = 256 * 1024;
const NOTICE_TEXT_UNITS: i64 = 16_384;

impl LogFiles {
    pub fn of(record: &LaunchRecord) -> Self {
        Self {
            stdout: PathBuf::from(&record.stdout_path),
            stderr: PathBuf::from(&record.stderr_path),
            combined: record.combined_path.as_deref().map(PathBuf::from),
            events: PathBuf::from(&record.logs_path),
        }
    }
}

#[derive(Default)]
struct StreamBuffer {
    /// The bytes after the last newline.
    raw: Vec<u8>,
    /// All bytes received.
    bytes: u64,
}

struct RunState {
    writer: LogWriter,
    seq: u64,
    stdout: StreamBuffer,
    stderr: StreamBuffer,
}

/// The log of one running launch. Calls are applied in call order.
#[derive(Clone)]
pub struct LaunchLogRun {
    launch_id: Arc<str>,
    logs: Arc<Shared>,
    state: Arc<tokio::sync::Mutex<RunState>>,
}

struct Shared {
    indexes: Indexes,
    notices: Arc<dyn Notices>,
    counters: Arc<dyn Counters>,
    publish_output: bool,
    runs: Mutex<Vec<Weak<tokio::sync::Mutex<RunState>>>>,
}

#[derive(Clone)]
pub struct LaunchLogs(Arc<Shared>);

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ServiceError> + Send + 'static,
) -> Result<T, ServiceError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| ServiceError::internal(error.to_string()))?
}

impl LaunchLogs {
    /// `publish_output` sends every line to clients as `launch.output`.
    pub fn new(
        notices: Arc<dyn Notices>,
        counters: Arc<dyn Counters>,
        publish_output: bool,
    ) -> Self {
        Self(Arc::new(Shared {
            indexes: Indexes::default(),
            notices,
            counters,
            publish_output,
            runs: Mutex::default(),
        }))
    }

    /// Starts capturing into the files of `record`, numbering events after `last_seq`.
    pub fn run(&self, record: &LaunchRecord, last_seq: u64) -> LaunchLogRun {
        let state = Arc::new(tokio::sync::Mutex::new(RunState {
            writer: LogWriter::new(LogFiles::of(record)),
            seq: last_seq,
            stdout: StreamBuffer::default(),
            stderr: StreamBuffer::default(),
        }));
        let mut runs = self.0.runs.lock().unwrap_or_else(PoisonError::into_inner);
        runs.retain(|run| run.strong_count() > 0);
        runs.push(Arc::downgrade(&state));
        LaunchLogRun {
            launch_id: record.id.as_str().into(),
            logs: self.0.clone(),
            state,
        }
    }

    pub async fn query(
        &self,
        record: &LaunchRecord,
        query: LaunchLogQuery,
    ) -> Result<LaunchLogsResult, ServiceError> {
        let logs = self.0.clone();
        let record = record.clone();
        blocking(move || {
            let path = PathBuf::from(&record.logs_path);
            let snapshot = logs.indexes.snapshot(&path)?;
            let page = query::query_events(&path, &snapshot, &query)?;
            let mode = query.mode.unwrap_or(LaunchLogQueryMode::Recent);
            Ok(LaunchLogsResult {
                mode: mode.as_str().to_owned(),
                preview_path: None,
                truncated: None,
                events: page.events,
                next_cursor: page.next_cursor,
                first_seq: page.first_seq,
                last_seq: page.last_seq,
                has_more_before: page.has_more_before,
                has_more_after: page.has_more_after,
                older_before_seq: page.older_before_seq,
                future_since_seq: page.future_since_seq,
                original_event_count: Some(page.original_event_count),
                displayed_event_count: Some(page.displayed_event_count),
                omitted_event_count: Some(page.omitted_event_count),
                stream_artifacts: Some(LaunchLogsResultStreamArtifacts {
                    stdout_path: record.stdout_path.clone(),
                    stderr_path: record.stderr_path.clone(),
                    events_path: record.logs_path.clone(),
                    combined_path: record.combined_path.clone(),
                    fidelity: if snapshot.reconstructed {
                        LaunchLogsResultStreamArtifactsFidelity::Reconstructed
                    } else {
                        LaunchLogsResultStreamArtifactsFidelity::Captured
                    },
                }),
                launch: record,
            })
        })
        .await
    }

    pub async fn latest_seq(&self, events_path: &Path) -> Result<u64, ServiceError> {
        let logs = self.0.clone();
        let path = events_path.to_owned();
        blocking(move || Ok(logs.indexes.snapshot(&path)?.last_seq)).await
    }

    /// Drops the index of a deleted launch.
    pub fn forget(&self, events_path: &Path) {
        self.0.indexes.forget(events_path);
    }

    /// Syncs and closes every open log file (daemon shutdown).
    pub async fn close_all(&self) {
        let runs: Vec<_> = {
            let runs = self.0.runs.lock().unwrap_or_else(PoisonError::into_inner);
            runs.iter().filter_map(Weak::upgrade).collect()
        };
        for run in runs {
            run.lock().await.writer.close();
        }
    }
}

impl LaunchLogRun {
    /// Stores the bytes and returns the events of the lines they completed.
    pub async fn capture(
        &self,
        stream: LaunchLogEventStream,
        bytes: Vec<u8>,
    ) -> Result<Vec<LaunchLogEvent>, ServiceError> {
        let started = Instant::now();
        let counters = &self.logs.counters;
        counters.count("launch.outputChunk", 1);
        counters.count("launch.outputBytes", text::decode_utf8(&bytes).len() as u64);
        let events = self
            .apply(move |state, indexes| {
                state.writer.append_output(&stream, &bytes)?;
                let events = state.split_lines(stream, &bytes);
                state.writer.append_events(&events, indexes)?;
                Ok(events)
            })
            .await;
        self.logs.counters.duration(
            "launch.outputCapture",
            started.elapsed().as_secs_f64() * 1000.0,
        );
        events
    }

    /// Turns the unfinished line of a stream into an event.
    pub async fn flush(
        &self,
        stream: LaunchLogEventStream,
    ) -> Result<Vec<LaunchLogEvent>, ServiceError> {
        self.apply(move |state, indexes| {
            let events: Vec<_> = state.take_line(stream).into_iter().collect();
            state.writer.append_events(&events, indexes)?;
            Ok(events)
        })
        .await
    }

    /// Flushes both streams at the end of a run, then syncs and closes the files.
    pub async fn finish(&self) -> Result<Vec<LaunchLogEvent>, ServiceError> {
        self.apply(|state, indexes| {
            let mut events = Vec::new();
            for stream in [LaunchLogEventStream::Stdout, LaunchLogEventStream::Stderr] {
                events.extend(state.take_line(stream));
            }
            state.writer.append_events(&events, indexes)?;
            state.writer.close();
            indexes.forget(&state.writer.files.events);
            Ok(events)
        })
        .await
    }

    pub async fn last_seq(&self) -> u64 {
        self.state.lock().await.seq
    }

    async fn apply(
        &self,
        work: impl FnOnce(&mut RunState, &Indexes) -> Result<Vec<LaunchLogEvent>, ServiceError>
        + Send
        + 'static,
    ) -> Result<Vec<LaunchLogEvent>, ServiceError> {
        // The lock is fair, so calls apply in the order they were made.
        let mut state = self.state.clone().lock_owned().await;
        let logs = self.logs.clone();
        let launch_id = self.launch_id.clone();
        blocking(move || {
            let events = work(&mut state, &logs.indexes)?;
            for event in &events {
                logs.counters.count("launch.outputLine", 1);
                if logs.publish_output {
                    let length = utf16::len(&event.line) as i64;
                    logs.notices.publish_ephemeral(
                        "launch.output",
                        json!({
                            "launchId": &*launch_id,
                            "stream": event.stream,
                            "text": utf16::slice(
                                &event.line,
                                (length - NOTICE_TEXT_UNITS).max(0),
                                None,
                            ),
                        }),
                    );
                    logs.counters.count("launch.outputPublication", 1);
                }
            }
            Ok(events)
        })
        .await
    }
}

impl RunState {
    fn split_lines(&mut self, stream: LaunchLogEventStream, chunk: &[u8]) -> Vec<LaunchLogEvent> {
        let buffer = match stream {
            LaunchLogEventStream::Stdout => &mut self.stdout,
            LaunchLogEventStream::Stderr => &mut self.stderr,
        };
        let mut combined = std::mem::take(&mut buffer.raw);
        let start = buffer.bytes - combined.len() as u64;
        combined.extend_from_slice(chunk);
        buffer.bytes += chunk.len() as u64;
        let total = buffer.bytes;

        let mut events = Vec::new();
        let mut position = 0;
        while let Some(found) = combined[position..].iter().position(|&byte| byte == b'\n') {
            let newline = position + found;
            let has_cr = newline > position && combined[newline - 1] == b'\r';
            let content_end = if has_cr { newline - 1 } else { newline };
            events.extend(line_event(
                &mut self.seq,
                &stream,
                &combined[position..content_end],
                (start + position as u64, start + newline as u64 + 1),
                if has_cr { 2 } else { 1 },
            ));
            position = newline + 1;
        }
        combined.drain(..position);
        // UTF-16 units never outnumber the bytes, so short buffers need no decoding.
        if combined.len() > MAX_BUFFERED_LOG_LINE_CHARS
            && utf16::len(&text::decode_utf8(&combined)) > MAX_BUFFERED_LOG_LINE_CHARS
        {
            events.extend(line_event(
                &mut self.seq,
                &stream,
                &combined,
                (total - combined.len() as u64, total),
                0,
            ));
            combined.clear();
        }
        match stream {
            LaunchLogEventStream::Stdout => self.stdout.raw = combined,
            LaunchLogEventStream::Stderr => self.stderr.raw = combined,
        }
        events
    }

    fn take_line(&mut self, stream: LaunchLogEventStream) -> Option<LaunchLogEvent> {
        let buffer = match stream {
            LaunchLogEventStream::Stdout => &mut self.stdout,
            LaunchLogEventStream::Stderr => &mut self.stderr,
        };
        let raw = std::mem::take(&mut buffer.raw);
        if raw.is_empty() {
            return None;
        }
        let end = buffer.bytes;
        line_event(
            &mut self.seq,
            &stream,
            &raw,
            (end - raw.len() as u64, end),
            0,
        )
    }
}

fn line_event(
    seq: &mut u64,
    stream: &LaunchLogEventStream,
    line: &[u8],
    (start, end): (u64, u64),
    terminator_bytes: u64,
) -> Option<LaunchLogEvent> {
    let decoded = text::decode_utf8(line);
    let cleaned = text::trim_end(&decoded);
    if cleaned.is_empty() {
        return None;
    }
    *seq += 1;
    Some(LaunchLogEvent {
        seq: *seq,
        ts: now_iso(),
        stream: *stream,
        level: classify(stream, cleaned),
        line: cleaned.to_owned(),
        raw: Some(LaunchLogEventRaw {
            start,
            end,
            terminator_bytes,
            fidelity: LaunchLogEventRawFidelity::Captured,
        }),
    })
}

pub(crate) fn now_iso() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64);
    date::to_iso_string(millis).unwrap_or_default()
}

fn pattern(source: &str) -> Option<Regex> {
    Regex::new(source).ok()
}

static WARNING: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"(?i)(?:^|[^A-Za-z0-9_-])(?:warn|warning)(?:$|[^A-Za-z0-9_-])"));

static STDOUT_ERROR: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(concat!(
        r"(?i)(?:^|[^A-Za-z0-9_-])(?:failed|failure|exception|fatal)(?:$|[^A-Za-z0-9_-])",
        r"|^\s*(?:error|failed|failure|fatal)(?::|(?-u:\b))",
        r"|^\s*(?:fatal\s+error|uncaught\s+exception|traceback)(?::|(?-u:\b))",
    ))
});

fn classify(stream: &LaunchLogEventStream, line: &str) -> LaunchLogEventLevel {
    let matches = |regex: &Option<Regex>| regex.as_ref().is_some_and(|regex| regex.is_match(line));
    if matches(&WARNING) {
        LaunchLogEventLevel::Warn
    } else if *stream == LaunchLogEventStream::Stderr || matches(&STDOUT_ERROR) {
        LaunchLogEventLevel::Error
    } else {
        LaunchLogEventLevel::Info
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
