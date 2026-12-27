//! The application log: `logs/application-YYYY-MM-DD.jsonl`, one writer in order.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use nerve_contracts::{
    ApplicationLogError, ApplicationLogLevel, ApplicationLogPruneRequest,
    ApplicationLogPruneResponse, ApplicationLogQuery, ApplicationLogQueryResponse,
    ApplicationLogRecord, ApplicationLogSource,
};
use nerve_storage::files;
use serde_json::{Map, Value};
use tokio::sync::{mpsc, oneshot};

use super::ids;
use crate::access::clock;

const DEFAULT_LIMIT: usize = 100;
/// How far back the next sequence number is looked for.
const HYDRATE_TAIL: usize = 2000;
const MODE: Option<u32> = Some(0o600);

/// A record before it has a number, an id and a time.
#[derive(Debug, Clone)]
pub struct Entry {
    pub level: ApplicationLogLevel,
    pub source: ApplicationLogSource,
    pub component: String,
    pub message: String,
    pub request_id: Option<String>,
    pub project_id: Option<String>,
    pub conversation_id: Option<String>,
    pub agent_id: Option<String>,
    pub run_id: Option<String>,
    pub tool_call_id: Option<String>,
    pub launch_id: Option<String>,
    pub duration_ms: Option<f64>,
    pub context: Option<Map<String, Value>>,
    pub error: Option<ApplicationLogError>,
}

impl Entry {
    pub fn new(
        level: ApplicationLogLevel,
        component: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Entry {
            level,
            source: ApplicationLogSource::Orchestrator,
            component: component.into(),
            message: message.into(),
            request_id: None,
            project_id: None,
            conversation_id: None,
            agent_id: None,
            run_id: None,
            tool_call_id: None,
            launch_id: None,
            duration_ms: None,
            context: None,
            error: None,
        }
    }
}

enum Command {
    Append(Box<ApplicationLogRecord>),
    Prune(
        Box<ApplicationLogPruneRequest>,
        oneshot::Sender<std::io::Result<ApplicationLogPruneResponse>>,
    ),
    Forget(HashSet<String>, oneshot::Sender<std::io::Result<()>>),
    Flush(oneshot::Sender<()>),
}

fn rank(level: ApplicationLogLevel) -> u8 {
    match level {
        ApplicationLogLevel::Debug => 0,
        ApplicationLogLevel::Info => 1,
        ApplicationLogLevel::Warn => 2,
        ApplicationLogLevel::Error => 3,
    }
}

#[derive(Clone)]
pub struct LogStore {
    directory: Arc<PathBuf>,
    /// The last number given out. Held while sending, so file order is number order.
    seq: Arc<Mutex<u64>>,
    writer: mpsc::UnboundedSender<Command>,
    /// `logging.level`: records below it are not kept.
    level: ApplicationLogLevel,
}

impl LogStore {
    /// Removes files past retention, continues the numbering and starts the writer.
    pub async fn open(directory: PathBuf, retention_days: u64) -> std::io::Result<Self> {
        files::ensure_private_dir(&directory)?;
        let cutoff = nerve_compat::date::to_iso_string(
            clock::system()() - retention_days as i64 * 24 * 60 * 60 * 1000,
        )
        .unwrap_or_default();
        for name in dated_files(&directory, &["application-", "desktop-"])? {
            let date = name.split_once('-').map_or("", |(_, rest)| rest);
            // A file is named after midnight of its day, which is before the cutoff.
            if date.get(..10) <= cutoff.get(..10) {
                let _ = std::fs::remove_file(directory.join(&name));
            }
        }
        let mut last = 0;
        for name in application_files(&directory)?.into_iter().rev() {
            let records: Vec<ApplicationLogRecord> =
                files::read_json_lines_tail(directory.join(name), HYDRATE_TAIL)
                    .await
                    .unwrap_or_default();
            if let Some(max) = records.iter().map(|record| record.seq).max() {
                last = max;
                break;
            }
        }
        let (writer, commands) = mpsc::unbounded_channel();
        tokio::spawn(write_loop(directory.clone(), commands));
        Ok(LogStore {
            directory: Arc::new(directory),
            seq: Arc::new(Mutex::new(last)),
            writer,
            level: ApplicationLogLevel::Debug,
        })
    }

    pub fn with_level(mut self, level: ApplicationLogLevel) -> Self {
        self.level = level;
        self
    }

    /// Queues one record. Warnings and errors are printed as well when `mirror` is set.
    pub fn write(&self, entry: Entry, mirror: bool) {
        if rank(entry.level) < rank(self.level) {
            return;
        }
        let mut seq = self.seq.lock().unwrap_or_else(|e| e.into_inner());
        let record = ApplicationLogRecord {
            seq: *seq + 1,
            id: ids::create("log"),
            ts: nerve_compat::date::to_iso_string(clock::system()()).unwrap_or_default(),
            level: entry.level,
            source: entry.source,
            component: non_empty(entry.component, "app"),
            message: non_empty(entry.message, "(no message)"),
            request_id: entry.request_id,
            project_id: entry.project_id,
            conversation_id: entry.conversation_id,
            agent_id: entry.agent_id,
            run_id: entry.run_id,
            tool_call_id: entry.tool_call_id,
            launch_id: entry.launch_id,
            duration_ms: entry.duration_ms,
            context: entry.context.map(|map| redact_map(map, 0)),
            error: entry.error,
        };
        *seq += 1;
        if mirror
            && matches!(
                record.level,
                ApplicationLogLevel::Warn | ApplicationLogLevel::Error
            )
        {
            // `ApplicationLogLayer` skips this target, so nothing is stored twice.
            let (source, component) = (record.source.as_str(), &record.component);
            if record.level == ApplicationLogLevel::Error {
                tracing::error!(target: "client", source, component, "{}", record.message);
            } else {
                tracing::warn!(target: "client", source, component, "{}", record.message);
            }
        }
        let _ = self.writer.send(Command::Append(Box::new(record)));
    }

    /// Waits until everything queued before this call is on disk.
    pub async fn flush(&self) {
        let (done, wait) = oneshot::channel();
        if self.writer.send(Command::Flush(done)).is_ok() {
            let _ = wait.await;
        }
    }

    pub async fn query(
        &self,
        query: ApplicationLogQuery,
    ) -> std::io::Result<ApplicationLogQueryResponse> {
        self.flush().await;
        let limit = query.limit.map_or(DEFAULT_LIMIT, |limit| limit as usize);
        let filter = Filter::from(&query);
        let names = application_files(&self.directory)?;
        if let Some(since) = query.since_seq {
            let mut matches = Vec::new();
            for name in names {
                let records: Vec<ApplicationLogRecord> =
                    files::read_json_lines(self.directory.join(name))
                        .await
                        .unwrap_or_default();
                matches.extend(
                    records
                        .into_iter()
                        .filter(|record| record.seq > since && filter.matches(record)),
                );
            }
            matches.sort_by_key(|record| record.seq);
            matches.truncate(limit);
            return Ok(ApplicationLogQueryResponse {
                next_cursor: matches.last().map_or(since, |record| record.seq),
                logs: matches,
                has_more_before: false,
            });
        }
        let filter = Arc::new(filter);
        let found: Arc<Mutex<Vec<ApplicationLogRecord>>> = Arc::default();
        for name in names.into_iter().rev() {
            let (filter, sink) = (filter.clone(), found.clone());
            let before = query.before_seq;
            files::visit_json_lines_reverse(
                self.directory.join(name),
                None,
                move |record: ApplicationLogRecord| {
                    if before.is_some_and(|before| record.seq >= before) || !filter.matches(&record)
                    {
                        return true;
                    }
                    let mut found = sink.lock().unwrap_or_else(|e| e.into_inner());
                    found.push(record);
                    found.len() <= limit
                },
            )
            .await?;
            if found.lock().unwrap_or_else(|e| e.into_inner()).len() > limit {
                break;
            }
        }
        let mut logs = std::mem::take(&mut *found.lock().unwrap_or_else(|e| e.into_inner()));
        let has_more_before = logs.len() > limit;
        logs.truncate(limit);
        logs.reverse();
        Ok(ApplicationLogQueryResponse {
            next_cursor: logs.last().map_or(0, |record| record.seq),
            logs,
            has_more_before,
        })
    }

    /// Removes the matching records; without a filter, every file.
    pub async fn prune(
        &self,
        request: ApplicationLogPruneRequest,
    ) -> std::io::Result<ApplicationLogPruneResponse> {
        let (done, wait) = oneshot::channel();
        let _ = self.writer.send(Command::Prune(Box::new(request), done));
        wait.await.map_err(|_| closed())?
    }

    /// Removes the records of deleted conversations.
    pub async fn forget_conversations(&self, ids: HashSet<String>) -> std::io::Result<()> {
        let (done, wait) = oneshot::channel();
        let _ = self.writer.send(Command::Forget(ids, done));
        wait.await.map_err(|_| closed())?
    }
}

fn closed() -> std::io::Error {
    std::io::Error::other("the log writer stopped")
}

async fn write_loop(directory: PathBuf, mut commands: mpsc::UnboundedReceiver<Command>) {
    while let Some(command) = commands.recv().await {
        match command {
            Command::Append(record) => {
                let day = record.ts.get(..10).unwrap_or("unknown");
                let path = directory.join(format!("application-{day}.jsonl"));
                if let Err(error) = files::append_json_lines(&path, &[record], MODE).await {
                    // Not `tracing`: that would come back here.
                    use std::io::Write;
                    let _ = writeln!(
                        std::io::stderr(),
                        "[nerve] cannot write the application log: {error}"
                    );
                }
            }
            Command::Prune(request, done) => {
                let _ = done.send(prune(&directory, &request).await);
            }
            Command::Forget(ids, done) => {
                let _ = done.send(forget(&directory, ids).await);
            }
            Command::Flush(done) => {
                let _ = done.send(());
            }
        }
    }
}

/// [`LogStore::prune`] on a directory no writer holds.
pub async fn prune(
    directory: &Path,
    request: &ApplicationLogPruneRequest,
) -> std::io::Result<ApplicationLogPruneResponse> {
    let filter = Filter::from(request);
    let everything = filter.is_empty();
    let (mut pruned, mut remaining) = (0, 0);
    for name in application_files(directory)? {
        let path = directory.join(name);
        let records: Vec<ApplicationLogRecord> =
            files::read_json_lines(&path).await.unwrap_or_default();
        let total = records.len() as u64;
        if everything {
            std::fs::remove_file(&path)?;
            pruned += total;
            continue;
        }
        let kept: Vec<_> = records
            .into_iter()
            .filter(|record| !filter.matches(record))
            .collect();
        pruned += total - kept.len() as u64;
        remaining += kept.len() as u64;
        files::rewrite_json_lines(&path, &kept, MODE).await?;
    }
    Ok(ApplicationLogPruneResponse { pruned, remaining })
}

/// Lines that are not records are kept as they are.
async fn forget(directory: &Path, ids: HashSet<String>) -> std::io::Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let paths: Vec<PathBuf> = application_files(directory)?
        .into_iter()
        .map(|name| directory.join(name))
        .collect();
    tokio::task::spawn_blocking(move || {
        for path in paths {
            let text = String::from_utf8_lossy(&std::fs::read(&path)?).into_owned();
            let kept: String = text
                .lines()
                .filter(|line| {
                    !serde_json::from_str::<Value>(line).is_ok_and(|record| {
                        record["conversationId"]
                            .as_str()
                            .is_some_and(|id| ids.contains(id))
                    })
                })
                .flat_map(|line| [line, "\n"])
                .collect();
            files::atomic_write_blocking(
                &path,
                kept.as_bytes(),
                files::WriteOptions::private(),
                None,
            )?;
        }
        Ok(())
    })
    .await
    .map_err(std::io::Error::other)?
}

fn application_files(directory: &Path) -> std::io::Result<Vec<String>> {
    dated_files(directory, &["application-"])
}

/// `<prefix>YYYY-MM-DD.jsonl`, oldest first.
fn dated_files(directory: &Path, prefixes: &[&str]) -> std::io::Result<Vec<String>> {
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let dated = |name: &str| {
        prefixes.iter().any(|prefix| {
            name.strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix(".jsonl"))
                .is_some_and(|date| {
                    date.len() == 10
                        && date.bytes().enumerate().all(|(index, byte)| match index {
                            4 | 7 => byte == b'-',
                            _ => byte.is_ascii_digit(),
                        })
                })
        })
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| dated(name))
        .collect();
    names.sort();
    Ok(names)
}

struct Filter {
    level: Option<ApplicationLogLevel>,
    source: Option<ApplicationLogSource>,
    /// The record field a value must equal.
    equal: Vec<(&'static str, String)>,
    contains: Option<String>,
}

macro_rules! filter_from {
    ($type:ty) => {
        impl From<&$type> for Filter {
            fn from(query: &$type) -> Self {
                let equal = [
                    ("component", &query.component),
                    ("requestId", &query.request_id),
                    ("projectId", &query.project_id),
                    ("conversationId", &query.conversation_id),
                    ("agentId", &query.agent_id),
                    ("runId", &query.run_id),
                    ("toolCallId", &query.tool_call_id),
                    ("launchId", &query.launch_id),
                ]
                .into_iter()
                .filter_map(|(field, value)| {
                    value
                        .clone()
                        .filter(|value| !value.is_empty())
                        .map(|value| (field, value))
                })
                .collect();
                Filter {
                    level: query.level,
                    source: query.source,
                    equal,
                    contains: query
                        .contains
                        .as_ref()
                        .filter(|text| !text.is_empty())
                        .map(|text| text.to_lowercase()),
                }
            }
        }
    };
}
filter_from!(ApplicationLogQuery);
filter_from!(ApplicationLogPruneRequest);

impl Filter {
    fn is_empty(&self) -> bool {
        self.level.is_none()
            && self.source.is_none()
            && self.equal.is_empty()
            && self.contains.is_none()
    }

    fn matches(&self, record: &ApplicationLogRecord) -> bool {
        if self.level.is_some_and(|level| record.level != level)
            || self.source.is_some_and(|source| record.source != source)
        {
            return false;
        }
        if self.equal.is_empty() && self.contains.is_none() {
            return true;
        }
        let Ok(json) = serde_json::to_value(record) else {
            return false;
        };
        self.equal
            .iter()
            .all(|(field, value)| json[field].as_str() == Some(value))
            && self.contains.as_ref().is_none_or(|text| {
                nerve_compat::json::stringify_value(&json)
                    .to_lowercase()
                    .contains(text)
            })
    }
}

fn non_empty(value: String, fallback: &str) -> String {
    if value.is_empty() {
        fallback.to_owned()
    } else {
        value
    }
}

fn sensitive(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "authorization",
        "cookie",
        "token",
        "apikey",
        "api_key",
        "password",
        "passwd",
        "secret",
        "credential",
        "privatekey",
    ]
    .iter()
    .any(|word| key.contains(word))
        // `private?key` with any one separator.
        || key.match_indices("private").any(|(at, word)| {
            let mut rest = key[at + word.len()..].chars();
            rest.next();
            rest.as_str().starts_with("key")
        })
}

fn redact_map(map: Map<String, Value>, depth: usize) -> Map<String, Value> {
    map.into_iter()
        .map(|(key, value)| {
            let value = if sensitive(&key) {
                Value::from("[Redacted]")
            } else {
                redact(value, depth + 1)
            };
            (key, value)
        })
        .collect()
}

fn redact(value: Value, depth: usize) -> Value {
    if depth > 8 {
        return Value::from("[Truncated]");
    }
    match value {
        Value::Array(items) => items
            .into_iter()
            .map(|item| redact(item, depth + 1))
            .collect(),
        Value::Object(map) => Value::Object(redact_map(map, depth)),
        other => other,
    }
}

#[cfg(test)]
#[path = "tests/log_store.rs"]
mod tests;
