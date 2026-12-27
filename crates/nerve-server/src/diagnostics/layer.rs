//! Sends `tracing` events of Nerve's own crates to the application log.

use std::fmt::Debug;
use std::sync::{Arc, OnceLock};

use nerve_contracts::{ApplicationLogError, ApplicationLogLevel};
use serde_json::{Map, Value};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

use super::log_store::{Entry, LogStore};

/// Filled once the home is ready, and only with logging on.
pub type LogSink = Arc<OnceLock<LogStore>>;

pub struct ApplicationLogLayer(pub LogSink);

impl<S: Subscriber> Layer<S> for ApplicationLogLayer {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let Some(store) = self.0.get() else {
            return;
        };
        let metadata = event.metadata();
        let level = match *metadata.level() {
            Level::ERROR => ApplicationLogLevel::Error,
            Level::WARN => ApplicationLogLevel::Warn,
            Level::INFO => ApplicationLogLevel::Info,
            _ => return,
        };
        if !metadata.target().starts_with("nerve") {
            return;
        }
        let component = metadata.target().rsplit("::").next().unwrap_or_default();
        let mut fields = Fields {
            entry: Entry::new(level, component, ""),
            context: Map::new(),
        };
        event.record(&mut fields);
        let Fields { mut entry, context } = fields;
        entry.context = (!context.is_empty()).then_some(context);
        // The subscriber that prints already mirrors to stderr.
        store.write(entry, false);
    }
}

struct Fields {
    entry: Entry,
    context: Map<String, Value>,
}

impl Fields {
    fn text(&mut self, name: &str, value: String) {
        let entry = &mut self.entry;
        match name {
            "message" => entry.message = value,
            "component" => entry.component = value,
            "request_id" => entry.request_id = Some(value),
            "project_id" => entry.project_id = Some(value),
            "conversation_id" => entry.conversation_id = Some(value),
            "agent_id" => entry.agent_id = Some(value),
            "run_id" => entry.run_id = Some(value),
            "tool_call_id" => entry.tool_call_id = Some(value),
            "launch_id" => entry.launch_id = Some(value),
            "error" => {
                entry.error = Some(ApplicationLogError {
                    name: None,
                    message: value,
                    stack: None,
                    cause: None,
                });
            }
            _ => {
                self.context.insert(name.to_owned(), value.into());
            }
        }
    }
}

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.text(field.name(), format!("{value:?}"));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.text(field.name(), value.to_owned());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.number(field.name(), value.into(), value as f64);
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.number(field.name(), value.into(), value as f64);
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.number(field.name(), value.into(), value);
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.context.insert(field.name().to_owned(), value.into());
    }
}

impl Fields {
    fn number(&mut self, name: &str, value: Value, millis: f64) {
        if name == "duration_ms" {
            self.entry.duration_ms = Some(millis);
        } else {
            self.context.insert(name.to_owned(), value);
        }
    }
}
