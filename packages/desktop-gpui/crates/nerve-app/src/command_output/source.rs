//! A background command's output file as a [`LogSource`]: a port of the web's
//! `async-bash-log-source.ts`. Cursors are byte offsets of line starts, which
//! also key the lines. A page that starts mid-line drops that partial line; an
//! unterminated last line is shown and read again (same key, longer text)
//! until it ends.

use std::cell::RefCell;
use std::rc::Rc;

use futures::FutureExt;
use futures::future::LocalBoxFuture;
use nerve_client::Client;
use nerve_client::contracts::operations::AsyncBashLogs;
use nerve_client::contracts::{AsyncBash, AsyncBashLogsResult, AsyncBashStatus};
use nerve_ui::components::log_window::{LogAfterPage, LogLine, LogPage};
use serde_json::{Value, json};

use crate::views::log_view::{LogFuture, LogSource};

/// Byte budget of one `asyncBash.logs` request (the server's maximum).
pub const PAGE_BYTES: u64 = 64 * 1024;

/// Sends an `asyncBash.logs` request and resolves with its result.
pub type Fetch = Rc<dyn Fn(Value) -> LocalBoxFuture<'static, Result<Value, String>>>;

/// `asyncBash.logs` over the conversation channel.
pub fn conversation_fetch(client: Client) -> Fetch {
    Rc::new(move |params| {
        let client = client.clone();
        async move {
            client
                .request_json::<AsyncBashLogs>(params)
                .await
                .map_err(|e| e.to_string())
        }
        .boxed_local()
    })
}

pub struct AsyncBashLogSource {
    conversation_id: String,
    bash_id: String,
    fetch: Fetch,
    /// The run's current state, refreshed by every response. Shared with the
    /// pane that shows the status and header.
    bash: Rc<RefCell<Option<AsyncBash>>>,
}

impl AsyncBashLogSource {
    pub fn new(
        conversation_id: impl Into<String>,
        bash_id: impl Into<String>,
        fetch: Fetch,
        bash: Rc<RefCell<Option<AsyncBash>>>,
    ) -> Self {
        Self {
            conversation_id: conversation_id.into(),
            bash_id: bash_id.into(),
            fetch,
            bash,
        }
    }

    fn request(&self, offset: Option<u64>, limit: u64) -> LogFuture<AsyncBashLogsResult> {
        let mut params = json!({
            "conversationId": self.conversation_id,
            "bashId": self.bash_id,
            "limit": limit,
        });
        if let Some(offset) = offset {
            params["offset"] = offset.into();
        }
        let request = (self.fetch)(params);
        let bash = self.bash.clone();
        async move {
            let value = request.await?;
            let result: AsyncBashLogsResult =
                serde_json::from_value(value).map_err(|e| format!("asyncBash.logs: {e}"))?;
            *bash.borrow_mut() = Some(result.bash.clone());
            Ok(result)
        }
        .boxed_local()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ByteLine {
    /// Byte offset of the line start in the output file.
    start: u64,
    /// Byte offset after the line and its newline.
    end: u64,
    text: String,
    terminated: bool,
}

fn split_lines(text: &str, offset: u64) -> Vec<ByteLine> {
    let parts: Vec<&str> = text.split('\n').collect();
    let mut lines = Vec::with_capacity(parts.len());
    let mut start = offset;
    for (index, part) in parts.iter().enumerate() {
        let terminated = index + 1 < parts.len();
        if !terminated && part.is_empty() {
            continue;
        }
        let end = start + part.len() as u64 + u64::from(terminated);
        lines.push(ByteLine {
            start,
            end,
            text: (*part).to_string(),
            terminated,
        });
        start = end;
    }
    lines
}

/// A terminal shows only what follows the last carriage return of a line.
fn visible_line(raw: &str) -> String {
    let line = raw.strip_suffix('\r').unwrap_or(raw);
    match line.rfind('\r') {
        Some(index) => line[index + 1..].to_string(),
        None => line.to_string(),
    }
}

/// Next read starts at the unterminated last line, so it is read again until it ends.
fn after_lines(lines: &[ByteLine], next_offset: u64) -> u64 {
    match lines.last() {
        Some(last) if !last.terminated => last.start,
        _ => next_offset,
    }
}

fn to_page(lines: &[ByteLine], fallback_start: u64, after: String) -> LogPage {
    let first = lines.first().map_or(fallback_start, |line| line.start);
    LogPage {
        lines: lines
            .iter()
            .map(|line| LogLine::new(line.start.to_string(), visible_line(&line.text)))
            .collect(),
        before: (first > 0).then(|| first.to_string()),
        after,
        truncated: false,
    }
}

/// A page that starts mid-file may start mid-line; that line is complete only
/// from the next page back. A page holding a single line keeps it as a
/// fragment of a very long line, so paging always makes progress.
fn without_partial_first(lines: Vec<ByteLine>, offset: u64) -> Vec<ByteLine> {
    if offset > 0 && lines.len() > 1 {
        lines.into_iter().skip(1).collect()
    } else {
        lines
    }
}

fn cursor(cursor: &str) -> Result<u64, String> {
    cursor
        .parse()
        .map_err(|_| format!("invalid command log cursor {cursor:?}"))
}

impl LogSource for AsyncBashLogSource {
    fn tail(&self, limit: usize) -> LogFuture<LogPage> {
        let request = self.request(None, PAGE_BYTES);
        async move {
            let page = request.await?.page;
            let offset = page.offset;
            let mut lines = without_partial_first(split_lines(&page.text, offset), offset);
            if lines.len() > limit {
                lines = lines.split_off(lines.len() - limit);
            }
            let after = after_lines(&lines, page.next_offset);
            Ok(to_page(&lines, page.next_offset, after.to_string()))
        }
        .boxed_local()
    }

    fn before(&self, cursor_text: &str, limit: usize) -> LogFuture<LogPage> {
        let end = match cursor(cursor_text) {
            Ok(end) => end,
            Err(e) => return async move { Err(e) }.boxed_local(),
        };
        if end == 0 {
            let after = cursor_text.to_string();
            return async move {
                Ok(LogPage {
                    lines: Vec::new(),
                    before: None,
                    after,
                    truncated: false,
                })
            }
            .boxed_local();
        }
        let start = end.saturating_sub(PAGE_BYTES);
        let request = self.request(Some(start), end - start);
        let after = cursor_text.to_string();
        async move {
            let page = request.await?.page;
            let offset = page.offset;
            let lines = split_lines(&page.text, offset)
                .into_iter()
                .filter(|line| line.end <= end)
                .collect();
            let mut lines = without_partial_first(lines, offset);
            if lines.len() > limit {
                lines = lines.split_off(lines.len() - limit);
            }
            Ok(to_page(&lines, end, after))
        }
        .boxed_local()
    }

    fn after(&self, cursor_text: &str, limit: usize) -> LogFuture<LogAfterPage> {
        let start = match cursor(cursor_text) {
            Ok(start) => start,
            Err(e) => return async move { Err(e) }.boxed_local(),
        };
        let request = self.request(Some(start), PAGE_BYTES);
        async move {
            let page = request.await?.page;
            let all = split_lines(&page.text, page.offset);
            let mut lines: Vec<ByteLine> = all.iter().take(limit).cloned().collect();
            // A full page without a newline cannot complete its line; move past it.
            let stuck = all.len() == 1
                && !all[0].terminated
                && page.next_offset.saturating_sub(page.offset) >= PAGE_BYTES;
            if stuck && let Some(last) = lines.last_mut() {
                last.terminated = true;
            }
            let after = if all.len() > limit {
                lines.last().map_or(start, |line| line.end)
            } else {
                after_lines(&lines, page.next_offset)
            };
            // Stop when no progress is possible yet (a character still being written).
            let more = after > start && (all.len() > limit || page.next_offset < page.total_bytes);
            Ok(LogAfterPage {
                page: to_page(&lines, start, after.to_string()),
                more,
            })
        }
        .boxed_local()
    }

    fn live(&self) -> bool {
        self.bash
            .borrow()
            .as_ref()
            .is_some_and(|bash| bash.status == AsyncBashStatus::Running)
    }
}

#[cfg(test)]
#[path = "tests/source.rs"]
mod tests;
