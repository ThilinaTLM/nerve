//! The desktop's records in `<home>/logs/desktop-YYYY-MM-DD.jsonl`, in the
//! server log's shape: its own warnings and errors, the daemon supervisor's
//! steps and the start-up times while application logging is on, and every
//! panic. `logs` is among the entries a fresh home may hold.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use nerve_log::{BoxedLayer, Record, is_nerve, records};
use serde_json::{Value, json};
use tracing::Level;

struct Sink {
    home: PathBuf,
    enabled: bool,
}

static SINK: OnceLock<Sink> = OnceLock::new();
static SEQ: AtomicU64 = AtomicU64::new(0);

/// Targets whose `info` records are kept, beside Nerve's warnings and errors.
const STEPS: [&str; 4] = [
    "nerve_gpui",
    "nerve::startup",
    "nerve_client::daemon",
    "nerve_client::supervisor",
];

/// Starts writing to `home`'s log, and records panics there.
pub fn open(home: &Path) {
    let _ = SINK.set(Sink {
        home: home.to_path_buf(),
        enabled: enabled(home, std::env::var("NERVE_LOGGING_ENABLED").ok()),
    });
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let Some(sink) = SINK.get() else { return };
        let message = info
            .payload_as_str()
            .unwrap_or("panic without a message")
            .to_string();
        let stack = format!(
            "{}{}",
            info.location()
                .map(|l| format!("at {l}\n"))
                .unwrap_or_default(),
            std::backtrace::Backtrace::force_capture()
        );
        // A crash is recorded whatever the logging setting says.
        append(
            &sink.home,
            json!({
                "level": "error",
                "component": "panic",
                "message": "The desktop client panicked",
                "error": { "name": "Panic", "message": message, "stack": stack },
            }),
        );
    }));
}

/// `NERVE_LOGGING_ENABLED`, else the home's `diagnostics.loggingEnabled`.
fn enabled(home: &Path, variable: Option<String>) -> bool {
    if let Some(value) = variable {
        return value == "1" || value == "true";
    }
    std::fs::read(home.join("config").join("daemon.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .is_some_and(|config| config["diagnostics"]["loggingEnabled"] == true)
}

/// Adds a line to today's file. `record` has everything but its number, id and source.
fn append(home: &Path, mut record: Value) {
    let ts = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    record["seq"] = (SEQ.fetch_add(1, Ordering::Relaxed) + 1).into();
    record["id"] = nerve_client::create_id("log").into();
    record["source"] = "desktop".into();
    record["ts"] = ts.as_str().into();
    let dir = home.join("logs");
    let written = std::fs::create_dir_all(&dir).and_then(|()| {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(format!("desktop-{}.jsonl", &ts[..10])))?;
        file.write_all(format!("{record}\n").as_bytes())
    });
    if let Err(e) = written {
        // Not through `tracing`, which would come back here.
        eprintln!("[nerve] writing the desktop log: {e}");
    }
}

/// Whether a record belongs in the file.
fn kept(level: &Level, target: &str) -> bool {
    match *level {
        Level::ERROR | Level::WARN => is_nerve(target),
        Level::INFO => STEPS.contains(&target),
        _ => false,
    }
}

/// Writes the desktop log, once [`open`] has named the home.
pub fn layer() -> BoxedLayer {
    records(Level::INFO, kept, |record| {
        if let Some(sink) = SINK.get().filter(|s| s.enabled)
            && !record.message.is_empty()
        {
            append(&sink.home, stored(record));
        }
    })
}

fn stored(record: Record) -> Value {
    let component = record.component().to_owned();
    let mut item = json!(nerve_app::client_log::item(record));
    item["component"] = component.into();
    item
}

#[cfg(test)]
#[path = "tests/logs.rs"]
mod tests;
