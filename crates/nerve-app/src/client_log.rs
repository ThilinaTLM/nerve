//! The client's warnings and errors, sent to the server's application log
//! (`POST /api/logs/client`). The programs install [`layer`]; the hub sends what
//! it queued.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::mpsc;
use gpui::{AppContext as _, Context, Task};
use nerve_client::contracts::{
    ApplicationLogError, ApplicationLogLevel, ClientApplicationLogRequest,
    ClientApplicationLogRequestLogsItem, ClientApplicationLogRequestLogsItemSource,
};
use nerve_log::{BoxedLayer, Record, is_nerve, records};
use tracing::Level;

use crate::hub::Hub;

const KEPT: usize = 200;
const BATCH: usize = 50;
const DELAY: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(10);
/// The browser and the phone app are both "web" to the server.
const SOURCE: ClientApplicationLogRequestLogsItemSource =
    if cfg!(any(target_family = "wasm", target_os = "android")) {
        ClientApplicationLogRequestLogsItemSource::Web
    } else {
        ClientApplicationLogRequestLogsItemSource::Desktop
    };

struct Queue {
    logs: VecDeque<ClientApplicationLogRequestLogsItem>,
    /// Wakes the sender.
    wake: Option<mpsc::UnboundedSender<()>>,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    logs: VecDeque::new(),
    wake: None,
});

fn queue() -> std::sync::MutexGuard<'static, Queue> {
    QUEUE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Drops the oldest past [`KEPT`].
fn trim(logs: &mut VecDeque<ClientApplicationLogRequestLogsItem>) {
    while logs.len() > KEPT {
        logs.pop_front();
    }
}

/// Queues Nerve's own warnings and errors for the server.
pub fn layer() -> BoxedLayer {
    records(
        Level::WARN,
        |_, target| is_nerve(target),
        |record| {
            if record.message.is_empty() {
                return;
            }
            let mut queue = queue();
            queue.logs.push_back(item(record));
            trim(&mut queue.logs);
            if let Some(wake) = &queue.wake {
                let _ = wake.unbounded_send(());
            }
        },
    )
}

/// The record in the shape of the server's log.
pub fn item(mut record: Record) -> ClientApplicationLogRequestLogsItem {
    ClientApplicationLogRequestLogsItem {
        level: match record.level {
            Level::ERROR => ApplicationLogLevel::Error,
            Level::WARN => ApplicationLogLevel::Warn,
            _ => ApplicationLogLevel::Info,
        },
        component: std::mem::take(&mut record.target),
        message: std::mem::take(&mut record.message),
        request_id: record.take("request_id"),
        project_id: record.take("project_id"),
        conversation_id: record.take("conversation_id"),
        agent_id: record.take("agent_id"),
        run_id: record.take("run_id"),
        tool_call_id: record.take("tool_call_id"),
        launch_id: record.take("launch_id"),
        duration_ms: record.take_number("duration_ms"),
        error: record.take("error").map(|message| ApplicationLogError {
            name: None,
            message,
            stack: None,
            cause: None,
        }),
        context: (!record.fields.is_empty()).then_some(record.fields),
        ts: Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        source: Some(SOURCE),
    }
}

/// Sends the queue while the hub lives. A server with logging off has no
/// route for it, so what is queued for it is dropped.
pub(crate) fn send(cx: &mut Context<Hub>) -> Task<()> {
    let (wake, mut woken) = mpsc::unbounded();
    queue().wake = Some(wake.clone());
    let _ = wake.unbounded_send(());
    cx.spawn(async move |hub, cx| {
        let mut retry = RETRY;
        let mut delay = DELAY;
        while woken.next().await.is_some() {
            cx.background_executor().timer(delay).await;
            while woken.try_recv().is_ok() {}
            let Ok((target, logging)) = hub.update(cx, |hub, cx| {
                let connection = hub.connection.read(cx);
                let logging = connection
                    .status()
                    .map(|status| status.capabilities.application_logs);
                (
                    hub.daemon.clone(),
                    logging.filter(|_| connection.is_connected()),
                )
            }) else {
                return;
            };
            let batch: Vec<_> = {
                let mut queue = queue();
                match logging {
                    Some(true) => {
                        let count = queue.logs.len().min(BATCH);
                        queue.logs.drain(..count).collect()
                    }
                    Some(false) => {
                        queue.logs.clear();
                        Vec::new()
                    }
                    // Not known yet: the next message tries again.
                    None => Vec::new(),
                }
            };
            if batch.is_empty() {
                continue;
            }
            let request = ClientApplicationLogRequest { logs: batch };
            let (sent, request) = cx
                .background_spawn(async move {
                    (
                        nerve_client::submit_client_logs(&target, &request).await,
                        request,
                    )
                })
                .await;
            match sent {
                Ok(()) => (retry, delay) = (RETRY, DELAY),
                Err(e) => {
                    // Below `warn`, so it does not queue itself.
                    tracing::debug!("sending client logs: {e:#}");
                    let mut queue = queue();
                    for item in request.logs.into_iter().rev() {
                        queue.logs.push_front(item);
                    }
                    trim(&mut queue.logs);
                    delay = retry;
                    retry = (retry * 2).min(RETRY_MAX);
                }
            }
            if !queue().logs.is_empty() {
                let _ = wake.unbounded_send(());
            }
        }
    })
}
