//! Sends `tracing` events of Nerve's own crates to the application log.

use std::sync::{Arc, OnceLock};

use nerve_contracts::{ApplicationLogError, ApplicationLogLevel};
use nerve_log::{BoxedLayer, Record, is_nerve, records};
use tracing::Level;

use super::log_store::{Entry, LogStore};

/// Filled once the home is ready, and only with logging on.
pub type LogSink = Arc<OnceLock<LogStore>>;

pub fn application_log(sink: LogSink) -> BoxedLayer {
    records(
        Level::INFO,
        |_, target| is_nerve(target),
        move |record| {
            if let Some(store) = sink.get() {
                // The layer that prints prints it already.
                store.write(entry(record), false);
            }
        },
    )
}

fn entry(mut record: Record) -> Entry {
    let level = match record.level {
        Level::ERROR => ApplicationLogLevel::Error,
        Level::WARN => ApplicationLogLevel::Warn,
        _ => ApplicationLogLevel::Info,
    };
    let component = record
        .take("component")
        .unwrap_or_else(|| record.component().to_owned());
    let mut entry = Entry::new(level, component, std::mem::take(&mut record.message));
    entry.request_id = record.take("request_id");
    entry.project_id = record.take("project_id");
    entry.conversation_id = record.take("conversation_id");
    entry.agent_id = record.take("agent_id");
    entry.run_id = record.take("run_id");
    entry.tool_call_id = record.take("tool_call_id");
    entry.launch_id = record.take("launch_id");
    entry.duration_ms = record.take_number("duration_ms");
    entry.error = record.take("error").map(|message| ApplicationLogError {
        name: None,
        message,
        stack: None,
        cause: None,
    });
    entry.context = (!record.fields.is_empty()).then_some(record.fields);
    entry
}
