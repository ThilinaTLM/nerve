//! What waits to be sent: live events per stream, coalesced notices, and how
//! events are cut into batches.

use nerve_compat::json::WholeNumber as _;
use nerve_contracts::{Coalescing, EventEnvelope, EventSpec, NotifyEvent};
use serde::Serialize;
use serde_json::{Value, json};

/// Buffered events and notices beyond which a session resyncs.
pub const MAX_BUFFERED_EVENTS: usize = 10_000;
/// Buffered bytes beyond which a session resyncs.
pub const MAX_BUFFERED_BYTES: usize = 16 * 1024 * 1024;
/// Notices kept for a slow client; the oldest are dropped.
pub const NOTICE_QUEUE_LIMIT: usize = 256;

fn encoded_len<T: Serialize>(value: &T) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    // Serializing into a counter cannot fail for protocol data.
    // json-writers: allow, only the byte count is kept
    let _ = serde_json::to_writer(&mut count, value);
    count.0
}

/// Live events not yet sent, per stream in the order the streams appeared.
#[derive(Default)]
pub struct LiveBuffer {
    streams: Vec<(String, Vec<EventEnvelope>)>,
    events: usize,
    bytes: usize,
}

impl LiveBuffer {
    pub fn push(&mut self, stream: &str, event: EventEnvelope) {
        self.events += 1;
        self.bytes += encoded_len(&event);
        match self.streams.iter_mut().find(|(name, _)| name == stream) {
            Some((_, events)) => events.push(event),
            None => self.streams.push((stream.to_string(), vec![event])),
        }
    }

    pub fn take(&mut self) -> Vec<(String, Vec<EventEnvelope>)> {
        self.events = 0;
        self.bytes = 0;
        std::mem::take(&mut self.streams)
    }

    pub fn len(&self) -> usize {
        self.events
    }

    pub fn is_empty(&self) -> bool {
        self.events == 0
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

/// Notices not yet sent, combined as their event asks.
#[derive(Default)]
pub struct NoticeBuffer {
    queue: Vec<(NotifyEvent, usize)>,
    bytes: usize,
}

impl NoticeBuffer {
    pub fn push(&mut self, event: NotifyEvent, spec: &EventSpec) {
        match spec.coalescing {
            Some(Coalescing::LatestByScope) => {
                let key = scope_key(&event, spec);
                if let Some(index) = self
                    .queue
                    .iter()
                    .position(|(queued, _)| scope_key(queued, spec) == key)
                {
                    self.bytes -= self.queue.remove(index).1;
                }
            }
            Some(Coalescing::ConcatDelta {
                field,
                offset_field,
                max_chars,
            }) => {
                if let Some((previous, size)) = self.queue.last_mut()
                    && let Some(merged) =
                        merge(previous, &event, spec, field, offset_field, max_chars)
                {
                    self.bytes -= *size;
                    *size = encoded_len(&merged);
                    self.bytes += *size;
                    *previous = merged;
                    return;
                }
            }
            None => {}
        }
        let size = encoded_len(&event);
        self.bytes += size;
        self.queue.push((event, size));
        while self.queue.len() > NOTICE_QUEUE_LIMIT {
            self.bytes -= self.queue.remove(0).1;
        }
    }

    pub fn take(&mut self) -> Vec<NotifyEvent> {
        self.bytes = 0;
        self.queue.drain(..).map(|(event, _)| event).collect()
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

fn scope_key(event: &NotifyEvent, spec: &EventSpec) -> String {
    let parts: Vec<String> = spec
        .scope
        .iter()
        .map(|path| {
            path.split('.')
                .try_fold(&event.data, |value, segment| value.get(segment))
                .map(Value::to_string)
                .unwrap_or_default()
        })
        .collect();
    format!("{}:{}", event.type_, parts.join(":"))
}

/// `previous` followed by `current` as one delta, if nothing lies between.
fn merge(
    previous: &NotifyEvent,
    current: &NotifyEvent,
    spec: &EventSpec,
    field: &str,
    offset_field: Option<&str>,
    max_chars: usize,
) -> Option<NotifyEvent> {
    if scope_key(previous, spec) != scope_key(current, spec) {
        return None;
    }
    let left = previous.data.get(field)?.as_str()?;
    let right = current.data.get(field)?.as_str()?;
    let left_len = nerve_compat::utf16::len(left);
    if left_len + nerve_compat::utf16::len(right) > max_chars {
        return None;
    }
    let mut merged = current.clone();
    let data = merged.data.as_object_mut()?;
    data.insert(field.to_string(), format!("{left}{right}").into());
    if let Some(name) = offset_field {
        let first = previous.data.get(name)?.whole_u64()?;
        let next = current.data.get(name)?.whole_u64()?;
        if next != first + left_len as u64 {
            return None;
        }
        data.insert(name.to_string(), json!(first));
    }
    Some(merged)
}

/// Cuts events into batches within the limits, also where the sequence jumps.
pub fn chunk(
    events: Vec<EventEnvelope>,
    max_events: usize,
    max_bytes: usize,
) -> Vec<Vec<EventEnvelope>> {
    let mut chunks = Vec::new();
    let mut current: Vec<EventEnvelope> = Vec::new();
    let mut bytes = 0;
    for event in events {
        let size = encoded_len(&event);
        let jump = current.last().is_some_and(|last| event.seq != last.seq + 1);
        if jump || current.len() >= max_events || (!current.is_empty() && bytes + size > max_bytes)
        {
            chunks.push(std::mem::take(&mut current));
            bytes = 0;
        }
        bytes += size;
        current.push(event);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

#[cfg(test)]
#[path = "tests/delivery.rs"]
mod tests;
