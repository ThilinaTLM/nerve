//! A launch run's output as a [`LogSource`]: a port of the web's
//! `launch-log-source.ts`. Cursors are the log events' sequence numbers; the
//! daemon's `launch.logs` pages them (500 at most).

use std::cell::Cell;
use std::rc::Rc;

use futures::FutureExt;
use futures::future::LocalBoxFuture;
use nerve_client::Client;
use nerve_client::contracts::operations::LaunchLogs;
use nerve_ui::components::log_window::{LogAfterPage, LogLevel, LogLine, LogPage, LogStream};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::views::log_view::{LogFuture, LogSource};

/// Sends a `launch.logs` request and resolves with its result.
pub type Fetch = Rc<dyn Fn(Value) -> LocalBoxFuture<'static, Result<Value, String>>>;

/// `launch.logs` over the workbench channel.
pub fn workbench_fetch(workbench: Client) -> Fetch {
    Rc::new(move |params| {
        let workbench = workbench.clone();
        async move {
            workbench
                .request_json::<LaunchLogs>(params)
                .await
                .map_err(|e| e.to_string())
        }
        .boxed_local()
    })
}

pub struct LaunchLogSource {
    launch_id: String,
    fetch: Fetch,
    /// The run is alive: its output can still grow. Kept current by the
    /// owner from the run's status.
    live: Rc<Cell<bool>>,
}

impl LaunchLogSource {
    pub fn new(launch_id: impl Into<String>, fetch: Fetch, live: Rc<Cell<bool>>) -> Self {
        Self {
            launch_id: launch_id.into(),
            fetch,
            live,
        }
    }

    fn request(&self, query: Query) -> LogFuture<LogResponse> {
        let request = (self.fetch)(query.params(&self.launch_id));
        async move {
            let value = request.await?;
            serde_json::from_value(value).map_err(|e| format!("launch.logs: {e}"))
        }
        .boxed_local()
    }
}

/// What the window asks of the daemon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Query {
    Recent { limit: usize },
    Before { seq: u64, limit: usize },
    Since { seq: u64, limit: usize },
}

impl Query {
    fn params(self, launch_id: &str) -> Value {
        match self {
            Query::Recent { limit } => {
                json!({ "launchId": launch_id, "mode": "recent", "limit": limit })
            }
            Query::Before { seq, limit } => json!({
                "launchId": launch_id, "mode": "recent", "beforeSeq": seq, "limit": limit,
            }),
            Query::Since { seq, limit } => json!({
                "launchId": launch_id, "mode": "since_cursor", "sinceSeq": seq, "limit": limit,
            }),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LogResponse {
    #[serde(default)]
    events: Vec<LogEvent>,
    #[serde(default)]
    next_cursor: u64,
    #[serde(default)]
    has_more_before: bool,
    #[serde(default)]
    has_more_after: bool,
    #[serde(default)]
    truncated: bool,
}

#[derive(Deserialize)]
struct LogEvent {
    seq: u64,
    #[serde(default)]
    ts: Option<String>,
    #[serde(default)]
    stream: Option<String>,
    #[serde(default)]
    level: Option<String>,
    #[serde(default)]
    line: String,
}

impl LogEvent {
    fn line(self) -> LogLine {
        LogLine {
            key: self.seq.to_string(),
            text: self.line,
            ts: self.ts,
            stream: match self.stream.as_deref() {
                Some("stdout") => Some(LogStream::Stdout),
                Some("stderr") => Some(LogStream::Stderr),
                _ => None,
            },
            level: match self.level.as_deref() {
                Some("info") => Some(LogLevel::Info),
                Some("warn") => Some(LogLevel::Warn),
                Some("error") => Some(LogLevel::Error),
                _ => None,
            },
        }
    }
}

impl LogResponse {
    fn page(self) -> LogPage {
        let before = self
            .events
            .first()
            .filter(|_| self.has_more_before)
            .map(|first| first.seq.to_string());
        LogPage {
            lines: self.events.into_iter().map(LogEvent::line).collect(),
            before,
            after: self.next_cursor.to_string(),
            truncated: self.truncated,
        }
    }
}

fn sequence(cursor: &str) -> Result<u64, String> {
    cursor
        .parse()
        .map_err(|_| format!("invalid launch log cursor {cursor:?}"))
}

impl LogSource for LaunchLogSource {
    fn tail(&self, limit: usize) -> LogFuture<LogPage> {
        let request = self.request(Query::Recent { limit });
        async move { Ok(request.await?.page()) }.boxed_local()
    }

    fn before(&self, cursor: &str, limit: usize) -> LogFuture<LogPage> {
        let query = sequence(cursor).map(|seq| Query::Before { seq, limit });
        match query {
            Ok(query) => {
                let request = self.request(query);
                async move { Ok(request.await?.page()) }.boxed_local()
            }
            Err(e) => async move { Err(e) }.boxed_local(),
        }
    }

    fn after(&self, cursor: &str, limit: usize) -> LogFuture<LogAfterPage> {
        let query = sequence(cursor).map(|seq| Query::Since { seq, limit });
        match query {
            Ok(query) => {
                let request = self.request(query);
                async move {
                    let response = request.await?;
                    let more = response.has_more_after;
                    Ok(LogAfterPage {
                        page: response.page(),
                        more,
                    })
                }
                .boxed_local()
            }
            Err(e) => async move { Err(e) }.boxed_local(),
        }
    }

    fn live(&self) -> bool {
        self.live.get()
    }

    /// Output and status notices refresh the window.
    fn pushed(&self) -> bool {
        true
    }
}

#[cfg(test)]
#[path = "tests/source.rs"]
mod tests;
