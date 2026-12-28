//! Text frames to messages and back, with the size limits and error codes of
//! Protocol v1. Decode order: size, JSON, envelope, kind, data.

use nerve_compat::json::WholeNumber as _;
use nerve_contracts::Contract;
use nerve_contracts::{
    ErrorData, EventBatchData, EventNotifyData, GoodbyeData, HeartbeatData, HelloData,
    NerveErrorCode, NerveMessage, ReadyData, RequestData, ResponseData, SubscriptionSetData,
    SubscriptionUpdatedData, WelcomeData,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

/// The limit until a `welcome` sets another.
pub const DEFAULT_MAX_MESSAGE_BYTES: usize = 1_048_576;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{message}")]
pub struct DecodeError {
    pub code: NerveErrorCode,
    pub message: String,
    pub details: Option<Box<Map<String, Value>>>,
}

impl DecodeError {
    fn new(code: NerveErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
        }
    }

    fn too_large() -> Self {
        Self::new(
            NerveErrorCode::MessageTooLarge,
            "Protocol message exceeds the configured byte limit",
        )
    }

    fn invalid(message: &str, kind: Option<&str>, path: &str, issue: impl Into<String>) -> Self {
        let mut details = Map::new();
        if let Some(kind) = kind {
            details.insert("kind".into(), kind.into());
        }
        details.insert(
            "issues".into(),
            json!([{ "path": path, "message": issue.into() }]),
        );
        Self {
            code: NerveErrorCode::InvalidMessage,
            message: message.into(),
            details: Some(Box::new(details)),
        }
    }
}

/// The frame of an outgoing message: its `JSON.stringify`, without the copy that
/// `nerve_compat::json::stringify` makes of the data, which can be megabytes.
pub fn encode(message: &NerveMessage, max_bytes: usize) -> Result<String, DecodeError> {
    const NO_DATA: &str = "null}";
    let head = NerveMessage {
        protocol: message.protocol,
        version: message.version,
        id: message.id.clone(),
        kind: message.kind.clone(),
        ts: message.ts.clone(),
        source: message.source.clone(),
        target: message.target.clone(),
        correlation_id: message.correlation_id.clone(),
        causation_id: message.causation_id.clone(),
        trace_id: message.trace_id.clone(),
        reply_to: message.reply_to.clone(),
        meta: message.meta.clone(),
        data: Value::Null,
    };
    let mut frame = nerve_compat::json::stringify(&head)
        .map_err(|error| DecodeError::new(NerveErrorCode::InvalidMessage, error.to_string()))?;
    // `data` is the last member.
    debug_assert!(frame.ends_with(NO_DATA));
    frame.truncate(frame.len() - NO_DATA.len());
    nerve_compat::json::stringify_into(&mut frame, &message.data);
    frame.push('}');
    if frame.len() > max_bytes {
        return Err(DecodeError::too_large());
    }
    Ok(frame)
}

/// Parses and checks one incoming frame. The data of a known kind has the shape
/// of its type; the envelope, and session and stream data, take no other keys.
pub fn decode(frame: &str, max_bytes: usize) -> Result<NerveMessage, DecodeError> {
    if frame.len() > max_bytes {
        return Err(DecodeError::too_large());
    }
    let value = nerve_compat::json::parse(frame)
        .map_err(|_| DecodeError::new(NerveErrorCode::InvalidJson, "Malformed JSON frame"))?;
    let message = envelope(&value)?;
    data(&message)?;
    Ok(message)
}

const ENVELOPE_KEYS: [&str; 13] = [
    "protocol",
    "version",
    "id",
    "kind",
    "ts",
    "source",
    "target",
    "correlationId",
    "causationId",
    "traceId",
    "replyTo",
    "meta",
    "data",
];
const PEER_KEYS: [&str; 4] = ["role", "id", "name", "instanceId"];

fn envelope(value: &Value) -> Result<NerveMessage, DecodeError> {
    check_envelope(value).map_err(|(path, issue)| {
        let other_version = value.get("protocol").and_then(Value::as_str) == Some("nerve")
            && value.get("version").and_then(Value::whole_i64) != Some(1);
        if other_version {
            DecodeError::new(
                NerveErrorCode::ProtocolVersionUnsupported,
                "Only Nerve Protocol version 1 is supported",
            )
        } else {
            DecodeError::invalid("Invalid protocol envelope", None, &path, issue)
        }
    })
}

fn check_envelope(value: &Value) -> Result<NerveMessage, (String, String)> {
    let fail = |path: &str, issue: &str| Err((path.to_string(), issue.to_string()));
    let Some(object) = value.as_object() else {
        return fail("", "Invalid input: expected object");
    };
    for (key, child) in object {
        if !ENVELOPE_KEYS.contains(&key.as_str()) {
            return fail("", &format!("Unrecognized key: \"{key}\""));
        }
        if child.is_null() && key != "data" {
            return fail(key, "Invalid input: unexpected null");
        }
    }
    for peer in ["source", "target"] {
        let Some(fields) = object.get(peer).and_then(Value::as_object) else {
            return fail(peer, "Invalid input: expected object");
        };
        for (key, child) in fields {
            if !PEER_KEYS.contains(&key.as_str()) {
                return fail(peer, &format!("Unrecognized key: \"{key}\""));
            }
            if key != "role" && !child.as_str().is_some_and(|text| short(text, 256)) {
                return fail(&format!("{peer}.{key}"), "Invalid string");
            }
        }
    }
    for key in ["id", "correlationId", "causationId", "traceId", "replyTo"] {
        if let Some(child) = object.get(key)
            && !child.as_str().is_some_and(|text| short(text, 256))
        {
            return fail(key, "Invalid string");
        }
    }
    let message = NerveMessage::deserialize(value)
        .map_err(|error| (String::new(), format!("Invalid input: {error}")))?;
    if !valid_kind(&message.kind) {
        return fail("kind", "Invalid string: must match pattern");
    }
    if !valid_datetime(&message.ts) {
        return fail("ts", "Invalid ISO datetime");
    }
    Ok(message)
}

fn short(text: &str, max: usize) -> bool {
    !text.is_empty() && text.chars().count() <= max
}

/// `a.b.c` in lower case, at most 128 characters.
fn valid_kind(kind: &str) -> bool {
    kind.len() <= 128
        && kind.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_lowercase())
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// `YYYY-MM-DDTHH:MM:SS[.f…]Z`.
fn valid_datetime(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 20
        && bytes[4] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':'
        && bytes.ends_with(b"Z")
        && nerve_compat::date::parse(text).is_some()
}

/// Deserializes the data of one kind, refusing keys its type does not name.
fn check<'a, T: Deserialize<'a>>(
    message: &'a NerveMessage,
    strict: Option<&[&str]>,
) -> Result<T, DecodeError> {
    const INVALID: &str = "Invalid protocol message data";
    let kind = Some(message.kind.as_str());
    if let (Some(keys), Some(object)) = (strict, message.data.as_object()) {
        for (key, child) in object {
            if !keys.contains(&key.as_str()) {
                let issue = format!("Unrecognized key: \"{key}\"");
                return Err(DecodeError::invalid(INVALID, kind, "", issue));
            }
            if child.is_null() && !matches!(key.as_str(), "firstSeq" | "lastSeq") {
                let issue = "Invalid input: unexpected null";
                return Err(DecodeError::invalid(INVALID, kind, key, issue));
            }
        }
    }
    T::deserialize(&message.data)
        .map_err(|error| DecodeError::invalid(INVALID, kind, "", format!("Invalid input: {error}")))
}

/// Data a server reads passes its whole schema, lengths and formats included:
/// the reference closes on any of it. What only a client reads stays lenient.
fn checked<T: Contract + DeserializeOwned>(message: &NerveMessage) -> Result<T, DecodeError> {
    nerve_contracts::decode(&message.data).map_err(|issues| {
        let issues: Vec<Value> = issues
            .0
            .iter()
            .take(8)
            .map(|issue| {
                let path: Vec<String> = issue.path.iter().map(path_segment).collect();
                json!({ "path": path.join("."), "message": issue.message })
            })
            .collect();
        let mut details = Map::new();
        details.insert("kind".into(), message.kind.as_str().into());
        details.insert("issues".into(), issues.into());
        DecodeError {
            code: NerveErrorCode::InvalidMessage,
            message: "Invalid protocol message data".into(),
            details: Some(Box::new(details)),
        }
    })
}

fn path_segment(segment: &Value) -> String {
    match segment {
        Value::String(text) => text.clone(),
        other => nerve_compat::json::stringify_value(other),
    }
}

fn data(message: &NerveMessage) -> Result<(), DecodeError> {
    match message.kind.as_str() {
        "hello" => {
            checked::<HelloData>(message)?;
        }
        "welcome" => {
            check::<WelcomeData>(
                message,
                Some(&[
                    "sessionId",
                    "acceptingPeer",
                    "acceptedVersion",
                    "capabilities",
                    "encoding",
                    "limits",
                    "heartbeat",
                ]),
            )?;
        }
        "ready" => {
            checked::<ReadyData>(message)?;
        }
        "heartbeat" => {
            checked::<HeartbeatData>(message)?;
        }
        "goodbye" => {
            checked::<GoodbyeData>(message)?;
        }
        "request" => {
            checked::<RequestData>(message)?;
        }
        "response" => {
            check::<ResponseData>(message, None)?;
        }
        "error" => {
            check::<ErrorData>(message, None)?;
        }
        "stream.subscription.set" => {
            let set = checked::<SubscriptionSetData>(message)?;
            let mut seen = std::collections::HashSet::new();
            if let Some(index) = set
                .streams
                .iter()
                .position(|cursor| !seen.insert(cursor.stream.as_str()))
            {
                return Err(DecodeError::invalid(
                    "Invalid protocol message data",
                    Some(&message.kind),
                    &format!("streams.{index}.stream"),
                    "stream subscriptions must not contain duplicate streams",
                ));
            }
        }
        "stream.subscription.updated" => {
            check::<SubscriptionUpdatedData>(
                message,
                Some(&[
                    "sessionId",
                    "subscriptionId",
                    "accepted",
                    "streams",
                    "reason",
                ]),
            )?;
        }
        "event.batch" => {
            check::<EventBatchData>(
                message,
                Some(&[
                    "stream", "batchId", "reason", "events", "firstSeq", "lastSeq",
                ]),
            )?;
        }
        "event.notify" => {
            check::<EventNotifyData>(message, Some(&["events"]))?;
        }
        other => {
            return Err(DecodeError::new(
                NerveErrorCode::UnknownMessageKind,
                format!("Unknown required message kind: {other}"),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/codec.rs"]
mod tests;
