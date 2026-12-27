//! The client's warnings and errors, sent to the server's application log
//! (`POST /api/logs/client`, the web's `client-logger.ts`). The binaries wrap
//! their logger in [`Forward`]; the hub sends what it queued.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::mpsc;
use gpui::{AppContext as _, Context, Task};
use nerve_client::contracts::{
    ApplicationLogLevel, ClientApplicationLogRequest, ClientApplicationLogRequestLogsItem,
    ClientApplicationLogRequestLogsItemSource,
};

use crate::hub::Hub;

const KEPT: usize = 200;
const BATCH: usize = 50;
const DELAY: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(10);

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

/// A logger that also queues Nerve's own warnings and errors for the server.
pub struct Forward<L>(pub L);

impl<L: log::Log> log::Log for Forward<L> {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        self.0.enabled(metadata)
    }

    fn log(&self, record: &log::Record) {
        self.0.log(record);
        if let Some(item) = item(record) {
            let mut queue = queue();
            queue.logs.push_back(item);
            trim(&mut queue.logs);
            if let Some(wake) = &queue.wake {
                let _ = wake.unbounded_send(());
            }
        }
    }

    fn flush(&self) {
        self.0.flush()
    }
}

fn item(record: &log::Record) -> Option<ClientApplicationLogRequestLogsItem> {
    let level = match record.level() {
        log::Level::Error => ApplicationLogLevel::Error,
        log::Level::Warn => ApplicationLogLevel::Warn,
        _ => return None,
    };
    let message = record.args().to_string();
    if !record.target().starts_with("nerve") || message.is_empty() {
        return None;
    }
    Some(ClientApplicationLogRequestLogsItem {
        level,
        component: record.target().to_string(),
        message,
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
        ts: Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        source: Some(ClientApplicationLogRequestLogsItemSource::Web),
    })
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
                    log::debug!("sending client logs: {e:#}");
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
