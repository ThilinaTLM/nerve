//! A plain Protocol v1 client. It uses no `nerve-*` crate, so that a fault in
//! the new contracts or protocol code cannot hide itself.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

static IDS: AtomicU64 = AtomicU64::new(1);

fn next_id(prefix: &str) -> String {
    format!("{prefix}_compare_{}", IDS.fetch_add(1, Ordering::Relaxed))
}

/// One event or notice a connection received.
#[derive(Clone, Debug)]
pub struct Received {
    pub channel: String,
    /// The stream of a batch; absent for notices.
    pub stream: Option<String>,
    pub kind: String,
    pub data: Value,
    /// A `wait` step took it.
    pub taken: bool,
}

pub type Inbox = Arc<Mutex<Vec<Received>>>;

enum Command {
    Request(String, Value, oneshot::Sender<Result<Value, Value>>),
    Subscribe(Value),
    Raw(String),
    Close,
}

pub struct Connection {
    commands: mpsc::UnboundedSender<Command>,
    /// What the server accepted of the requested capabilities.
    pub capabilities: Vec<String>,
    task: tokio::task::JoinHandle<()>,
}

fn now() -> String {
    // Seconds precision is enough: peers only check the shape.
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (days, rest) = (seconds / 86400, seconds % 86400);
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

impl Connection {
    /// Connects, says hello and ready.
    pub async fn open(
        port: u16,
        channel: &str,
        token: &str,
        operations: &[String],
        inbox: Inbox,
    ) -> Result<Self, String> {
        let url = format!("ws://127.0.0.1:{port}/ws/{channel}");
        let mut request = url.into_client_request().map_err(|e| e.to_string())?;
        let bearer = format!("Bearer {token}")
            .parse()
            .map_err(|_| "token is not a header value")?;
        request.headers_mut().insert("authorization", bearer);
        let (mut socket, _) = tokio_tungstenite::connect_async(request)
            .await
            .map_err(|e| format!("cannot connect to /ws/{channel}: {e}"))?;

        let source =
            json!({ "role": "ui", "id": "compare", "instanceId": "compare_1", "name": "compare" });
        let envelope = move |id: &str, kind: &str, target: &Value, data: Value| {
            json!({ "protocol": "nerve", "version": 1, "id": id, "kind": kind, "ts": now(),
                "source": source, "target": target, "data": data })
            .to_string()
        };
        let mut capabilities = vec![
            "encoding.json".to_owned(),
            "event.notify".to_owned(),
            "stream.subscription.v1".to_owned(),
        ];
        let required = capabilities.clone();
        capabilities.extend(operations.iter().map(|op| format!("operation.{op}")));
        let hello = envelope(
            &next_id("msg"),
            "hello",
            &json!({ "role": "workbench_server" }),
            json!({ "requestedVersion": 1, "capabilities": capabilities,
                "requiredCapabilities": required, "encodings": ["json"] }),
        );
        socket
            .send(Message::text(hello))
            .await
            .map_err(|e| e.to_string())?;
        let welcome = tokio::time::timeout(Duration::from_secs(20), async {
            while let Some(message) = socket.next().await {
                let Message::Text(text) = message.map_err(|e| e.to_string())? else {
                    continue;
                };
                let message: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                match message["kind"].as_str() {
                    Some("welcome") => return Ok(message["data"].clone()),
                    Some("error") => return Err(format!("handshake refused: {}", message["data"])),
                    _ => {}
                }
            }
            Err("closed during the handshake".to_owned())
        })
        .await
        .map_err(|_| "handshake timed out")??;
        let session = welcome["sessionId"].as_str().unwrap_or_default().to_owned();
        let target = welcome["acceptingPeer"].clone();
        let accepted = welcome["capabilities"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect();
        let ready = envelope(
            &next_id("msg"),
            "ready",
            &target,
            json!({ "sessionId": session }),
        );
        socket
            .send(Message::text(ready))
            .await
            .map_err(|e| e.to_string())?;

        let interval = welcome["heartbeat"]["intervalMs"]
            .as_u64()
            .unwrap_or(15_000);
        let (commands, mut queue) = mpsc::unbounded_channel();
        let channel = channel.to_owned();
        let task = tokio::spawn(async move {
            let mut pending = std::collections::HashMap::new();
            let mut beat = tokio::time::interval(Duration::from_millis(interval.max(500)));
            loop {
                let frame = tokio::select! {
                    _ = beat.tick() => envelope(&next_id("msg"), "heartbeat", &target,
                        json!({ "sessionId": session, "sentAt": now() })),
                    command = queue.recv() => match command {
                        Some(Command::Request(method, params, reply)) => {
                            let id = next_id("msg");
                            let mut body = json!({ "method": method, "timeoutMs": 60_000 });
                            if !params.is_null() {
                                body["params"] = params;
                            }
                            pending.insert(id.clone(), reply);
                            envelope(&id, "request", &target, body)
                        }
                        Some(Command::Subscribe(streams)) => envelope(
                            &next_id("msg"), "stream.subscription.set", &target,
                            json!({ "sessionId": session, "subscriptionId": next_id("sub"), "streams": streams })),
                        Some(Command::Raw(text)) => text,
                        Some(Command::Close) => {
                            let goodbye = envelope(&next_id("msg"), "goodbye", &target,
                                json!({ "sessionId": session, "reason": "client_closing" }));
                            let _ = socket.send(Message::text(goodbye)).await;
                            let _ = socket.close(None).await;
                            return;
                        }
                        None => return,
                    },
                    message = socket.next() => {
                        let Some(Ok(message)) = message else { return };
                        if let Message::Text(text) = message {
                            receive(&text, &channel, &inbox, &mut pending);
                        }
                        continue;
                    }
                };
                if socket.send(Message::text(frame)).await.is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            commands,
            capabilities: accepted,
            task,
        })
    }

    /// `Err` holds the error payload of a refused request.
    pub async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Result<Value, Value>, String> {
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(Command::Request(method.to_owned(), params, reply))
            .map_err(|_| "the connection is closed")?;
        match tokio::time::timeout(timeout, answer).await {
            Ok(Ok(answer)) => Ok(answer),
            Ok(Err(_)) => Err(format!("the connection closed while waiting for {method}")),
            Err(_) => Err(format!("no reply to {method} within {timeout:?}")),
        }
    }

    pub fn subscribe(&self, stream: &str, after: u64) {
        let streams = json!([{ "stream": stream, "processedSeq": after }]);
        let _ = self.commands.send(Command::Subscribe(streams));
    }

    pub fn raw(&self, text: String) {
        let _ = self.commands.send(Command::Raw(text));
    }

    /// Says goodbye, or drops the socket.
    pub async fn close(self, abrupt: bool) {
        if abrupt {
            self.task.abort();
        } else if self.commands.send(Command::Close).is_ok() {
            let _ = tokio::time::timeout(Duration::from_secs(5), self.task).await;
        }
    }
}

type Pending = std::collections::HashMap<String, oneshot::Sender<Result<Value, Value>>>;

fn receive(text: &str, channel: &str, inbox: &Inbox, pending: &mut Pending) {
    let Ok(message) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let kind = message["kind"].as_str().unwrap_or_default();
    let correlation = message["replyTo"]
        .as_str()
        .or(message["correlationId"].as_str());
    let data = &message["data"];
    let push = |stream: Option<&str>, kind: &str, data: Value| {
        inbox.lock().expect("inbox").push(Received {
            channel: channel.to_owned(),
            stream: stream.map(str::to_owned),
            kind: kind.to_owned(),
            data,
            taken: false,
        });
    };
    match kind {
        "response" | "error" => {
            let Some(reply) = correlation.and_then(|id| pending.remove(id)) else {
                push(None, kind, data.clone());
                return;
            };
            let _ = reply.send(if kind == "response" && data["ok"] == true {
                Ok(data["result"].clone())
            } else {
                Err(data.clone())
            });
        }
        "event.batch" | "event.notify" => {
            let stream = data["stream"].as_str();
            for event in data["events"].as_array().into_iter().flatten() {
                let name = event["type"].as_str().unwrap_or_default();
                let mut value = json!({ "data": event["data"] });
                if let Some(seq) = event.get("seq").filter(|_| stream.is_some()) {
                    value["seq"] = seq.clone();
                }
                push(stream, name, value);
            }
        }
        "stream.subscription.updated" => push(
            None,
            kind,
            json!({ "accepted": data["accepted"], "streams": data["streams"] }),
        ),
        "goodbye" => push(None, kind, json!({ "reason": data["reason"] })),
        _ => {}
    }
}
