//! Builds the messages one peer sends.

use nerve_contracts::{NerveMessage, NerveMessageProtocol, PeerDescriptor, lit};
use serde::Serialize;
use serde_json::Value;

use crate::ids::{iso_now, message_id};

/// A message from `source` to `target` with a fresh id and the current time.
pub fn message<T: Serialize>(
    kind: &str,
    data: &T,
    source: &PeerDescriptor,
    target: &PeerDescriptor,
) -> NerveMessage {
    NerveMessage {
        protocol: NerveMessageProtocol::Nerve,
        version: lit::Int,
        id: message_id(),
        kind: kind.to_string(),
        ts: iso_now(),
        source: source.clone(),
        target: target.clone(),
        correlation_id: None,
        causation_id: None,
        trace_id: None,
        reply_to: None,
        meta: None,
        // Protocol data types serialize without failing.
        data: serde_json::to_value(data).unwrap_or(Value::Null),
    }
}
