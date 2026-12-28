//! An event as data, for the layers that store or send it.

use std::fmt::{self, Debug, Display};

use serde_json::{Map, Value};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_log::NormalizeEvent;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

#[derive(Debug, Clone)]
pub struct Record {
    pub level: Level,
    /// The module that logged it.
    pub target: String,
    pub message: String,
    pub fields: Map<String, Value>,
}

impl Record {
    fn new(event: &Event<'_>) -> Self {
        // A record of the `log` crate has its own module only here.
        let normalized = event.normalized_metadata();
        let metadata = normalized.as_ref().unwrap_or_else(|| event.metadata());
        let mut record = Record {
            level: *metadata.level(),
            target: metadata.target().to_owned(),
            message: String::new(),
            fields: Map::new(),
        };
        event.record(&mut record);
        record
    }

    /// The last part of the target.
    pub fn component(&self) -> &str {
        self.target.rsplit("::").next().unwrap_or_default()
    }

    /// Removes a field and returns it as text.
    pub fn take(&mut self, name: &str) -> Option<String> {
        self.fields.remove(name).map(|value| match value {
            Value::String(text) => text,
            other => other.to_string(),
        })
    }

    /// Removes a field if it is a number.
    pub fn take_number(&mut self, name: &str) -> Option<f64> {
        let number = self.fields.get(name)?.as_f64()?;
        self.fields.remove(name);
        Some(number)
    }

    fn insert(&mut self, field: &Field, value: Value) {
        // What the bridge adds about a `log` record; `new` has read it.
        if !field.name().starts_with("log.") {
            self.fields.insert(field.name().to_owned(), value);
        }
    }

    fn text(&mut self, field: &Field, value: String) {
        if field.name() == "message" {
            self.message = value;
        } else {
            self.insert(field, value.into());
        }
    }
}

/// The message and its fields, for a log that shows level and target itself.
impl Display for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        for (name, value) in &self.fields {
            write!(f, " {name}={value}")?;
        }
        Ok(())
    }
}

impl Visit for Record {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.text(field, format!("{value:?}"));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.text(field, value.to_owned());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.insert(field, value.into());
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.insert(field, value.into());
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.insert(field, value.into());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.insert(field, value.into());
    }
}

pub(crate) struct Records<W>(pub W);

impl<S: Subscriber, W: Fn(Record) + 'static> Layer<S> for Records<W> {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        (self.0)(Record::new(event));
    }
}
