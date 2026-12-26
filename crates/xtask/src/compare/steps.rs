//! Runs the steps of a scenario against one server.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::client::{Connection, Inbox};
use super::server::{Implementation, Server, Slot, Surroundings, token};
use super::snapshot;
use crate::fake_provider::FakeProvider;

/// Where a run's files are; the same paths for both sides.
pub struct Places {
    pub slot: Slot,
    pub project: PathBuf,
    pub user_home: PathBuf,
    pub bin: PathBuf,
    pub logs: PathBuf,
    pub proxy: String,
    pub run_id: String,
}

pub struct Session<'a> {
    pub places: &'a Places,
    pub fake: &'a FakeProvider,
    pub implementation: Implementation,
    /// What `server: { start: { with: "other" } }` starts.
    pub other: Implementation,
    pub label: String,
    pub operations: Vec<String>,
    pub bindings: HashMap<String, Value>,
    pub inbox: Inbox,
    /// Replies and responses, in step order.
    pub replies: Vec<Value>,
    pub snapshots: Map<String, Value>,
    server: Option<Server>,
    connections: HashMap<String, Connection>,
}

impl<'a> Session<'a> {
    pub fn new(
        places: &'a Places,
        fake: &'a FakeProvider,
        implementation: Implementation,
        other: Implementation,
        label: &str,
        operations: Vec<String>,
        mut bindings: HashMap<String, Value>,
    ) -> Self {
        let path = |p: &PathBuf| json!(p.to_string_lossy());
        bindings.insert("project".into(), path(&places.project));
        bindings.insert("home".into(), path(&places.slot.home));
        bindings.insert("userHome".into(), path(&places.user_home));
        bindings.insert("fake".into(), json!(fake.url()));
        Self {
            places,
            fake,
            implementation,
            other,
            label: label.to_owned(),
            operations,
            bindings,
            inbox: Inbox::default(),
            replies: Vec::new(),
            snapshots: Map::new(),
            server: None,
            connections: HashMap::new(),
        }
    }

    fn surroundings(&self) -> Surroundings<'a> {
        let places: &'a Places = self.places;
        Surroundings {
            slot: &places.slot,
            user_home: &places.user_home,
            bin: &places.bin,
            logs: &places.logs,
            proxy: &places.proxy,
            run_id: &places.run_id,
        }
    }

    pub async fn start(&mut self, other: bool) -> Result<(), String> {
        let implementation = if other {
            &self.other
        } else {
            &self.implementation
        };
        let mut server = Server::start(implementation, &self.surroundings(), &self.label)?;
        server.ready(&self.places.slot).await?;
        self.server = Some(server);
        Ok(())
    }

    /// Waits until no event has arrived for a while. A server publishes after
    /// it writes, so a matching row does not mean the events are here; closing
    /// or reading too early would differ from run to run.
    pub async fn settle(&self) {
        const QUIET: Duration = Duration::from_millis(500);
        if self.connections.is_empty() {
            return;
        }
        let count = || self.inbox.lock().expect("inbox").len();
        let deadline = Instant::now() + Duration::from_secs(5);
        let (mut seen, mut since) = (count(), Instant::now());
        while since.elapsed() < QUIET && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if count() != seen {
                (seen, since) = (count(), Instant::now());
            }
        }
    }

    pub async fn stop(&mut self) -> Result<(), String> {
        self.settle().await;
        for (_, connection) in self.connections.drain() {
            connection.close(false).await;
        }
        match self.server.take() {
            Some(server) => server.stop().await,
            None => Ok(()),
        }
    }

    /// The operations of the scenario that the server does not offer.
    pub async fn missing(&mut self, needs: &[String]) -> Result<Vec<String>, String> {
        let mut offered = Vec::new();
        for channel in ["workbench", "conversations"] {
            // A channel the new server does not have yet offers nothing.
            if let Ok(connection) = self.open(channel).await {
                offered.extend(connection.capabilities.iter().cloned());
                connection.close(false).await;
            }
        }
        self.inbox.lock().expect("inbox").clear();
        Ok(needs
            .iter()
            .filter(|need| !offered.contains(&format!("operation.{need}")))
            .cloned()
            .collect())
    }

    async fn open(&self, channel: &str) -> Result<Connection, String> {
        let slot = &self.places.slot;
        Connection::open(
            slot.http,
            channel,
            &token(&slot.home)?,
            &self.operations,
            self.inbox.clone(),
        )
        .await
    }

    /// The connection of a name, opening the channel of that name if needed.
    async fn connection(&mut self, name: &str) -> Result<&Connection, String> {
        if !self.connections.contains_key(name) {
            let connection = self.open(name).await?;
            self.connections.insert(name.to_owned(), connection);
        }
        Ok(&self.connections[name])
    }

    pub async fn run(&mut self, steps: &[Value]) -> Result<(), String> {
        for (number, step) in steps.iter().enumerate() {
            let label = step["name"]
                .as_str()
                .map_or_else(|| describe(step), str::to_owned);
            let at = format!("step {} ({label})", number + 1);
            Box::pin(self.step(step))
                .await
                .map_err(|e| format!("{at}: {e}"))?;
        }
        Ok(())
    }

    async fn step(&mut self, step: &Value) -> Result<(), String> {
        if let Some(variable) = step["forEach"].as_str() {
            let list = self.substitute(&json!(variable))?;
            let name = step["as"].as_str().ok_or("forEach needs `as`")?.to_owned();
            let nested = step["do"].as_array().ok_or("forEach needs `do`")?;
            for item in list.as_array().ok_or("forEach needs a list")? {
                self.bindings.insert(name.clone(), item.clone());
                self.run(nested).await?;
            }
            return Ok(());
        }
        let step = &self.substitute(step)?;
        if let Some(channel) = step["connect"].as_str() {
            let name = step["as"].as_str().unwrap_or(channel).to_owned();
            let connection = self.open(channel).await?;
            self.connections.insert(name, connection);
        } else if let Some(name) = step["disconnect"].as_str() {
            // What the server already sent counts as received.
            self.settle().await;
            let connection = self.connections.remove(name).ok_or("not connected")?;
            connection
                .close(step["abrupt"].as_bool().unwrap_or(false))
                .await;
        } else if step.get("rpc").is_some() {
            self.rpc(step).await?;
        } else if step.get("http").is_some() {
            self.http(step).await?;
        } else if let Some(subscribe) = step.get("subscribe") {
            let stream = subscribe["stream"]
                .as_str()
                .ok_or("subscribe needs a stream")?;
            let channel = subscribe["on"].as_str().unwrap_or("conversations");
            let after = subscribe["after"].as_u64().unwrap_or(0);
            self.connection(channel).await?;
            let answers = self.subscription_answers();
            self.connections[channel].subscribe(stream, after);
            // Later steps count on being subscribed. A server that does not answer shows
            // in the comparison.
            let deadline = Instant::now() + Duration::from_secs(10);
            while self.subscription_answers() == answers && Instant::now() < deadline {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        } else if let Some(raw) = step.get("raw") {
            let text = raw["text"].as_str().ok_or("raw needs `text`")?.to_owned();
            let channel = raw["on"].as_str().unwrap_or("conversations");
            self.connection(channel).await?.raw(text);
        } else if let Some(wait) = step.get("wait") {
            self.wait(wait, step).await?;
        } else if let Some(gate) = step["release"].as_str() {
            self.fake.release(gate);
        } else if step.get("server").is_some() {
            self.server_step(&step["server"]).await?;
        } else if let Some(change) = step.get("fs") {
            if let Some(path) = change["write"].as_str() {
                let content = change["content"].as_str().unwrap_or_default();
                if let Some(parent) = std::path::Path::new(path).parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::write(path, content).map_err(|e| format!("{path}: {e}"))?;
            } else if let Some(path) = change["remove"].as_str() {
                std::fs::remove_file(path).map_err(|e| format!("{path}: {e}"))?;
            } else {
                return Err("fs needs `write` or `remove`".into());
            }
        } else if let Some(argv) = step["exec"].as_array() {
            let argv: Vec<&str> = argv.iter().filter_map(Value::as_str).collect();
            let (program, rest) = argv.split_first().ok_or("exec needs a program")?;
            let status = std::process::Command::new(program)
                .args(rest)
                .current_dir(&self.places.project)
                .env("HOME", &self.places.user_home)
                .status()
                .map_err(|e| format!("{program}: {e}"))?;
            if !status.success() {
                return Err(format!("{argv:?} failed with {status}"));
            }
        } else if let Some(name) = step["snapshot"].as_str() {
            let taken = self.snapshot()?;
            self.snapshots.insert(name.to_owned(), taken);
        } else {
            return Err(format!("unknown step {step}"));
        }
        Ok(())
    }

    pub fn snapshot(&self) -> Result<Value, String> {
        let home = &self.places.slot.home;
        Ok(json!({
            "files": snapshot::files(home),
            "database": snapshot::database(home)?,
            "project": snapshot::files(&self.places.project),
        }))
    }

    /// The channel that offers an operation; `conversations` when both or
    /// neither do.
    async fn channel_of(&mut self, method: &str) -> Result<&'static str, String> {
        let wanted = format!("operation.{method}");
        if self
            .connection("conversations")
            .await?
            .capabilities
            .contains(&wanted)
        {
            return Ok("conversations");
        }
        Ok(match self.connection("workbench").await {
            Ok(connection) if connection.capabilities.contains(&wanted) => "workbench",
            _ => "conversations",
        })
    }

    async fn rpc(&mut self, step: &Value) -> Result<(), String> {
        let rpc = &step["rpc"];
        let method = rpc["method"].as_str().ok_or("rpc needs a method")?;
        let channel = match rpc["on"].as_str() {
            Some(channel) => channel,
            None => self.channel_of(method).await?,
        };
        let timeout = duration(&rpc["timeout"])?.unwrap_or(Duration::from_secs(60));
        let answer = self
            .connection(channel)
            .await?
            .request(method, rpc["params"].clone(), timeout)
            .await?;
        let expected = expectation(&step["expect"], &self.label).unwrap_or("ok");
        let (got, reply) = match &answer {
            Ok(result) => ("ok", json!({ "ok": result })),
            Err(error) => (
                error["code"]
                    .as_str()
                    .or(error["error"]["code"].as_str())
                    .unwrap_or("error"),
                json!({ "error": error }),
            ),
        };
        self.replies
            .push(json!({ "call": method, "reply": reply.clone() }));
        if got != expected && expected != "any" {
            return Err(format!("{method} answered {reply}, expected {expected}"));
        }
        self.bind(step, &reply["ok"])
    }

    async fn http(&mut self, step: &Value) -> Result<(), String> {
        let http = &step["http"];
        let path = http["path"].as_str().ok_or("http needs a path")?;
        let method: reqwest::Method = http["method"]
            .as_str()
            .unwrap_or("GET")
            .parse()
            .map_err(|_| "unknown HTTP method")?;
        let url = format!("http://127.0.0.1:{}{path}", self.places.slot.http);
        let mut request = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("HTTP client")
            .request(method.clone(), url);
        if http["auth"].as_str() != Some("none") {
            request = request.bearer_auth(token(&self.places.slot.home)?);
        }
        for (name, value) in http["headers"].as_object().into_iter().flatten() {
            request = request.header(name, value.as_str().unwrap_or_default());
        }
        if let Some(body) = http.get("body") {
            request = request
                .header("content-type", "application/json")
                .body(body.to_string());
        }
        let response = request.send().await.map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let kind = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let text = response.text().await.map_err(|e| e.to_string())?;
        let body = serde_json::from_str(&text).unwrap_or(Value::String(text));
        let reply = json!({ "status": status, "contentType": kind, "body": body });
        self.replies
            .push(json!({ "call": format!("{method} {path}"), "reply": reply.clone() }));
        if let Some(expected) = step["expect"].as_u64()
            && expected != u64::from(status)
        {
            return Err(format!(
                "{method} {path} answered {reply}, expected {expected}"
            ));
        }
        self.bind(step, &reply)
    }

    fn bind(&mut self, step: &Value, from: &Value) -> Result<(), String> {
        for (name, path) in step["bind"].as_object().into_iter().flatten() {
            let path = path.as_str().ok_or("bind paths are strings")?;
            let value = lookup(from, path)
                .ok_or_else(|| format!("nothing at {path} to bind `{name}` in {from}"))?;
            self.bindings.insert(name.clone(), value.clone());
        }
        Ok(())
    }

    fn subscription_answers(&self) -> usize {
        let inbox = self.inbox.lock().expect("inbox");
        inbox
            .iter()
            .filter(|e| e.kind == "stream.subscription.updated")
            .count()
    }

    async fn wait(&mut self, wait: &Value, step: &Value) -> Result<(), String> {
        let timeout = duration(&wait["timeout"])?.unwrap_or(Duration::from_secs(30));
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(found) = self.found(wait)? {
                return self.bind(step, &found);
            }
            if Instant::now() > deadline {
                let seen: Vec<String> = {
                    let inbox = self.inbox.lock().expect("inbox");
                    inbox
                        .iter()
                        .rev()
                        .take(6)
                        .map(|e| {
                            format!(
                                "  {} {}",
                                e.kind,
                                e.data.to_string().chars().take(300).collect::<String>()
                            )
                        })
                        .collect()
                };
                return Err(format!(
                    "waited {timeout:?} for {wait}; the newest frames were:\n{}",
                    seen.join("\n")
                ));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn found(&self, wait: &Value) -> Result<Option<Value>, String> {
        let pattern = wait.get("match").cloned().unwrap_or(json!({}));
        if let Some(kind) = wait["event"].as_str() {
            let mut inbox = self.inbox.lock().expect("inbox");
            let found = inbox
                .iter_mut()
                .find(|e| !e.taken && e.kind == kind && matches(&pattern, &e.data["data"]));
            return Ok(found.map(|event| {
                event.taken = true;
                event.data["data"].clone()
            }));
        }
        if let Some(gate) = wait["gate"].as_str() {
            return Ok(self.fake.gate_reached(gate).then_some(Value::Null));
        }
        if let Some(count) = wait["providerRequests"].as_u64() {
            return Ok((self.fake.log().len() as u64 >= count).then_some(Value::Null));
        }
        if let Some(path) = wait["file"].as_str() {
            return Ok(std::path::Path::new(path).exists().then_some(Value::Null));
        }
        if let Some(sql) = wait["db"].as_str() {
            let rows = snapshot::query(&self.places.slot.home, sql);
            return Ok(rows.into_iter().find(|row| matches(&pattern, row)));
        }
        Err("wait needs event, gate, providerRequests, file or db".into())
    }

    async fn server_step(&mut self, action: &Value) -> Result<(), String> {
        match action.as_str() {
            Some("stop") => self.stop().await,
            Some("kill") => {
                self.settle().await;
                for (_, connection) in self.connections.drain() {
                    connection.close(true).await;
                }
                if let Some(server) = self.server.take() {
                    server.kill().await;
                }
                Ok(())
            }
            Some("start") => self.start(false).await,
            None if action["start"]["with"] == "other" => {
                // Only the candidate side changes implementation.
                self.start(self.label == "candidate").await
            }
            _ => Err("server is `stop`, `kill`, `start` or { start: { with: \"other\" } }".into()),
        }
    }

    /// Replaces `${name}` and `${name.path}`; a string that is one variable
    /// keeps the value's type.
    fn substitute(&self, value: &Value) -> Result<Value, String> {
        Ok(match value {
            Value::String(text) => {
                let variable = |name: &str| {
                    let (name, path) = name.split_once('.').unwrap_or((name, ""));
                    self.bindings
                        .get(name)
                        .and_then(|value| lookup(value, path))
                        .ok_or_else(|| format!("${{{name}}} is not bound"))
                };
                if let Some(name) = text.strip_prefix("${").and_then(|t| t.strip_suffix('}'))
                    && !name.contains('}')
                {
                    return variable(name).cloned();
                }
                let mut out = String::new();
                let mut rest = text.as_str();
                while let Some(start) = rest.find("${") {
                    let Some(length) = rest[start..].find('}') else {
                        break;
                    };
                    let found = variable(&rest[start + 2..start + length])?;
                    out += &rest[..start];
                    match found {
                        Value::String(text) => out += text,
                        other => out += &other.to_string(),
                    }
                    rest = &rest[start + length + 1..];
                }
                Value::String(out + rest)
            }
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|item| self.substitute(item))
                    .collect::<Result<_, _>>()?,
            ),
            Value::Object(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(key, item)| Ok((key.clone(), self.substitute(item)?)))
                    .collect::<Result<_, String>>()?,
            ),
            other => other.clone(),
        })
    }
}

/// `$.a.0.b`, `a.0.b` or empty.
pub fn lookup<'v>(value: &'v Value, path: &str) -> Option<&'v Value> {
    path.trim_start_matches('$')
        .split('.')
        .filter(|part| !part.is_empty())
        .try_fold(value, |value, part| match value {
            Value::Array(items) => items.get(part.parse::<usize>().ok()?),
            other => other.get(part),
        })
}

/// Whether `value` holds everything `pattern` names. A list pattern's items
/// must each match some item.
pub fn matches(pattern: &Value, value: &Value) -> bool {
    match (pattern, value) {
        (Value::Object(pattern), Value::Object(value)) => pattern
            .iter()
            .all(|(key, pattern)| value.get(key).is_some_and(|value| matches(pattern, value))),
        (Value::Array(pattern), Value::Array(value)) => pattern
            .iter()
            .all(|pattern| value.iter().any(|value| matches(pattern, value))),
        (pattern, value) => pattern == value,
    }
}

fn expectation<'v>(expect: &'v Value, label: &str) -> Option<&'v str> {
    expect.as_str().or_else(|| expect[label].as_str())
}

fn duration(value: &Value) -> Result<Option<Duration>, String> {
    let Some(text) = value.as_str() else {
        return Ok(None);
    };
    let seconds = text
        .strip_suffix('s')
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| format!("`{text}` is not a duration such as \"20s\""))?;
    Ok(Some(Duration::from_secs(seconds)))
}

fn describe(step: &Value) -> String {
    if let Some(method) = step["rpc"]["method"].as_str() {
        return method.to_owned();
    }
    let text = step.to_string();
    text.chars().take(100).collect()
}

#[cfg(test)]
#[path = "tests/steps.rs"]
mod tests;
