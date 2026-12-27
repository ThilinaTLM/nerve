//! How long the parts of a start took: `logs/startup.jsonl` names the slow one.

use std::time::Instant;

use serde_json::{Map, Value};

/// Consecutive parts, each measured from the end of the one before.
pub struct Parts {
    since: Instant,
    parts: Vec<(&'static str, u64)>,
}

impl Default for Parts {
    fn default() -> Self {
        Parts {
            since: Instant::now(),
            parts: Vec::new(),
        }
    }
}

impl Parts {
    /// `part` ends now.
    pub fn end(&mut self, part: &'static str) {
        let ms = self.since.elapsed().as_millis() as u64;
        tracing::debug!(part, duration_ms = ms, "started");
        self.parts.push((part, ms));
        self.since = Instant::now();
    }

    pub fn to_json(&self) -> Value {
        let parts = self.parts.iter();
        Value::Object(Map::from_iter(
            parts.map(|(part, ms)| ((*part).to_owned(), (*ms).into())),
        ))
    }
}
