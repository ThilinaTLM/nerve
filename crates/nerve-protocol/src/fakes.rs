//! In-memory implementations of the ports, for tests of services and sessions.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use nerve_contracts::{ApiError, EventEnvelope};
use serde_json::Value;

use crate::ports::{NoticeSink, StreamSource};

/// One notice as it was published.
#[derive(Clone, Debug, PartialEq)]
pub struct Published {
    /// `None` for all clients.
    pub connections: Option<Vec<String>>,
    pub event_type: String,
    pub data: Value,
}

/// Records what is published.
#[derive(Default)]
pub struct RecordedNotices(Mutex<Vec<Published>>);

impl RecordedNotices {
    pub fn take(&self) -> Vec<Published> {
        std::mem::take(&mut lock(&self.0))
    }
}

impl NoticeSink for RecordedNotices {
    fn publish(&self, event_type: &str, data: Value) {
        lock(&self.0).push(Published {
            connections: None,
            event_type: event_type.into(),
            data,
        });
    }

    fn publish_to(&self, connections: &[String], event_type: &str, data: Value) {
        lock(&self.0).push(Published {
            connections: Some(connections.to_vec()),
            event_type: event_type.into(),
            data,
        });
    }
}

/// Streams held in memory.
#[derive(Default)]
pub struct MemoryStreams {
    streams: Mutex<HashMap<String, Vec<EventEnvelope>>>,
    /// Streams whose reads fail.
    broken: Mutex<Vec<String>>,
}

impl MemoryStreams {
    pub fn create(&self, stream: &str) {
        lock(&self.streams).entry(stream.into()).or_default();
    }

    /// Appends the next event of `stream` and returns it.
    pub fn append(&self, stream: &str, event_type: &str, data: Value) -> EventEnvelope {
        let mut streams = lock(&self.streams);
        let events = streams.entry(stream.into()).or_default();
        let seq = events.len() as u64 + 1;
        let event = EventEnvelope {
            seq,
            id: format!("evt_{stream}_{seq}"),
            ts: "2026-01-01T00:00:00.000Z".into(),
            type_: event_type.into(),
            data,
        };
        events.push(event.clone());
        event
    }

    pub fn break_stream(&self, stream: &str) {
        lock(&self.broken).push(stream.into());
    }
}

#[async_trait]
impl StreamSource for MemoryStreams {
    async fn bounds(&self, stream: &str) -> Result<Option<u64>, ApiError> {
        Ok(lock(&self.streams)
            .get(stream)
            .map(|events| events.len() as u64))
    }

    async fn read(
        &self,
        stream: &str,
        after_seq: u64,
        max_events: u64,
    ) -> Result<Vec<EventEnvelope>, ApiError> {
        if lock(&self.broken).iter().any(|broken| broken == stream) {
            return Err(ApiError::internal("unreadable"));
        }
        Ok(lock(&self.streams)
            .get(stream)
            .into_iter()
            .flatten()
            .filter(|event| event.seq > after_seq)
            .take(max_events as usize)
            .cloned()
            .collect())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
