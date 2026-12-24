//! The HTTP listener, the gates and the request log.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::response::Response;
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

use super::request::facts;
use super::script::{Reply, Rule};
use super::wire::{Api, Stream, encode};

/// One request as it arrived.
#[derive(Clone, Debug)]
pub struct Recorded {
    pub method: String,
    pub path: String,
    pub headers: BTreeMap<String, String>,
    pub body: String,
    /// The rule that answered; absent: none matched.
    pub rule: Option<usize>,
    /// The client went away before the reply was complete.
    pub closed_early: bool,
}

#[derive(Default)]
struct State_ {
    rules: Vec<Rule>,
    used: Vec<u32>,
    log: Vec<Recorded>,
    reached: HashSet<String>,
    released: HashSet<String>,
    all_open: bool,
    generation: u64,
}

#[derive(Clone)]
struct Shared {
    state: Arc<Mutex<State_>>,
    changed: watch::Sender<u64>,
}

impl Shared {
    fn with<T>(&self, change: impl FnOnce(&mut State_) -> T) -> T {
        let result = change(&mut self.state.lock().expect("fake provider state"));
        self.changed.send_modify(|count| *count += 1);
        result
    }

    async fn gate(&self, name: &str) {
        let mut changes = self.changed.subscribe();
        let generation = self.with(|state| {
            state.reached.insert(name.to_owned());
            state.generation
        });
        loop {
            let open = {
                let state = self.state.lock().expect("fake provider state");
                // A reset ends the replies of the run before.
                state.all_open || state.released.contains(name) || state.generation != generation
            };
            if open || changes.changed().await.is_err() {
                return;
            }
        }
    }
}

pub struct FakeProvider {
    shared: Shared,
    port: u16,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for FakeProvider {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl FakeProvider {
    /// Listens on loopback; port 0 picks a free one.
    pub async fn start(port: u16) -> std::io::Result<Self> {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
        let port = listener.local_addr()?.port();
        let shared = Shared {
            state: Arc::default(),
            changed: watch::channel(0).0,
        };
        let router = Router::new().fallback(answer).with_state(shared.clone());
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Ok(Self { shared, port, task })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// New rules, an empty log and closed gates.
    pub fn reset(&self, rules: Vec<Rule>) {
        self.shared.with(|state| {
            *state = State_ {
                used: vec![0; rules.len()],
                rules,
                generation: state.generation + 1,
                ..State_::default()
            };
        });
    }

    pub fn release(&self, gate: &str) {
        self.shared.with(|state| {
            state.released.insert(gate.to_owned());
        });
    }

    pub fn open_all_gates(&self) {
        self.shared.with(|state| state.all_open = true);
    }

    pub fn gate_reached(&self, gate: &str) -> bool {
        let state = self.shared.state.lock().expect("fake provider state");
        state.reached.contains(gate)
    }

    pub fn log(&self) -> Vec<Recorded> {
        let state = self.shared.state.lock().expect("fake provider state");
        state.log.clone()
    }
}

fn plain(status: u16, headers: &BTreeMap<String, String>, body: String) -> Response {
    let mut response = Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header(header::CONTENT_TYPE, "application/json");
    for (name, value) in headers {
        response = response.header(name, value);
    }
    response
        .body(Body::from(body))
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

async fn answer(
    State(shared): State<Shared>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let path = uri
        .path_and_query()
        .map_or_else(|| uri.path().to_owned(), ToString::to_string);
    let text = String::from_utf8_lossy(&body).into_owned();
    let headers: BTreeMap<String, String> = headers
        .iter()
        .map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.as_str().to_owned(), value)
        })
        .collect();
    let mut record = Recorded {
        method: method.to_string(),
        path: path.clone(),
        headers,
        body: text.clone(),
        rule: None,
        closed_early: false,
    };
    if uri.path().starts_with("/oauth/") {
        let index = shared.with(|state| {
            state.log.push(record);
            state.log.len()
        });
        return oauth(uri.path(), &text, index);
    }
    let api = Api::of_path(uri.path());
    let facts = api.map(|api| (api, facts(api, uri.path(), &text)));
    let (index, reply) = shared.with(|state| {
        let found = facts.as_ref().and_then(|(_, facts)| {
            state.rules.iter().enumerate().find(|(number, rule)| {
                rule.times.is_none_or(|times| state.used[*number] < times)
                    && rule.when.matches(facts)
            })
        });
        let found = found.map(|(number, rule)| (number, rule.respond.clone()));
        if let Some((number, _)) = &found {
            state.used[*number] += 1;
            record.rule = Some(*number);
        }
        state.log.push(record);
        (state.log.len() - 1, found.map(|(_, reply)| reply))
    });
    let (Some((api, facts)), Some(reply)) = (facts, reply) else {
        let error =
            json!({ "error": { "message": format!("fake provider: no rule matches {path}") } });
        return plain(500, &BTreeMap::new(), error.to_string());
    };
    if let Some(status) = reply.status.filter(|status| *status != 200) {
        let body = reply.body.clone().unwrap_or(Value::Null).to_string();
        return plain(status, &reply.headers, body);
    }
    let stream = encode(api, &facts.model, &reply);
    let (sender, receiver) = mpsc::channel::<Result<Bytes, std::io::Error>>(1);
    tokio::spawn(send(shared, index, reply.clone(), stream, sender));
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache");
    for (name, value) in &reply.headers {
        response = response.header(name, value);
    }
    let body = Body::from_stream(futures::stream::unfold(receiver, |mut receiver| async {
        receiver.recv().await.map(|item| (item, receiver))
    }));
    response
        .body(body)
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

/// Feeds one reply into its response body at the scripted pace.
async fn send(
    shared: Shared,
    index: usize,
    reply: Reply,
    stream: Stream,
    sender: mpsc::Sender<Result<Bytes, std::io::Error>>,
) {
    let gate_after = reply.gate_after.unwrap_or(stream.first_delta);
    let closed = |shared: &Shared| {
        shared.with(|state| {
            if let Some(record) = state.log.get_mut(index) {
                record.closed_early = true;
            }
        });
    };
    for (number, event) in stream.events.iter().enumerate() {
        if reply.cut_after == Some(number) {
            let _ = sender
                .send(Err(std::io::Error::other("scripted connection cut")))
                .await;
            return;
        }
        if number == gate_after
            && let Some(gate) = &reply.gate
        {
            tokio::select! {
                () = shared.gate(gate) => {}
                () = sender.closed() => return closed(&shared),
            }
        }
        if reply.delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(reply.delay_ms)).await;
        }
        let size = reply.chunk_bytes.unwrap_or(event.len()).max(1);
        for piece in event.as_bytes().chunks(size) {
            if sender
                .send(Ok(Bytes::copy_from_slice(piece)))
                .await
                .is_err()
            {
                return closed(&shared);
            }
        }
    }
}

/// A fake OAuth2 service: authorization code, device code and refresh with
/// rotation. `error=<name>` in a request makes it fail with that error.
fn oauth(path: &str, body: &str, number: usize) -> Response {
    let empty = BTreeMap::new();
    if let Some(error) = body.split('&').find_map(|pair| pair.strip_prefix("error=")) {
        return plain(400, &empty, json!({ "error": error }).to_string());
    }
    let reply = match path {
        "/oauth/device" => json!({ "device_code": "fake-device", "user_code": "FAKE-CODE",
            "verification_uri": "http://127.0.0.1/verify", "interval": 1, "expires_in": 600 }),
        "/oauth/token" => json!({ "access_token": format!("fake-access-{number}"),
            "refresh_token": format!("fake-refresh-{number}"), "token_type": "Bearer",
            "expires_in": 3600 }),
        _ => return plain(404, &empty, json!({ "error": "not_found" }).to_string()),
    };
    plain(200, &empty, reply.to_string())
}

#[cfg(test)]
#[path = "tests/server.rs"]
mod tests;
