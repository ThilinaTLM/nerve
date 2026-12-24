//! Turns what one side produced into the surfaces that are compared.

use serde_json::{Map, Value, json};

use super::client::Received;
use crate::fake_provider::Recorded;

/// Headers that name the client library or the connection, not the request.
fn transport_header(name: &str) -> bool {
    matches!(
        name,
        "host" | "content-length" | "user-agent" | "connection" | "accept-encoding"
    ) || name.starts_with("x-stainless-")
}

/// Order is kept within each stream, and for notices within each type, because
/// notices of different types race.
pub fn events(received: &[Received]) -> Value {
    let mut groups: Map<String, Value> = Map::new();
    for event in received {
        let key = match &event.stream {
            Some(stream) => format!("stream:{stream}"),
            None => format!("notice:{}:{}", event.channel, event.kind),
        }
        .replace('/', ":");
        let item = json!({ "type": event.kind, "event": event.data });
        if let Some(list) = groups
            .entry(key)
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
        {
            list.push(item);
        }
    }
    Value::Object(groups)
}

/// Requests in the order of the rules that answered, because titles and
/// classification run beside turns.
pub fn provider(mut log: Vec<Recorded>) -> Value {
    log.sort_by_key(|request| request.rule.unwrap_or(usize::MAX));
    log.into_iter()
        .map(|request| {
            let headers: Map<String, Value> = request
                .headers
                .into_iter()
                .filter(|(name, _)| !transport_header(name))
                .map(|(name, value)| (name, json!(value)))
                .collect();
            json!({
                "rule": request.rule,
                "method": request.method,
                "path": request.path,
                "headers": headers,
                "body": request.body,
                "closedEarly": request.closed_early,
            })
        })
        .collect()
}
