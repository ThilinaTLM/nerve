//! The desktop's records in `<home>/logs/desktop-YYYY-MM-DD.jsonl`, in the
//! server log's shape: its own warnings and errors, the daemon supervisor's
//! steps and the start-up times while application logging is on, and every
//! panic. `logs` is among the entries a fresh home may hold.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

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
            "error",
            "panic",
            "The desktop client panicked",
            Some(json!({ "name": "Panic", "message": message, "stack": stack })),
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

fn append(home: &Path, level: &str, component: &str, message: &str, error: Option<Value>) {
    let ts = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut record = json!({
        "seq": SEQ.fetch_add(1, Ordering::Relaxed) + 1,
        "id": nerve_client::create_id("log"),
        "ts": ts,
        "level": level,
        "source": "desktop",
        "component": component,
        "message": message,
    });
    if let Some(error) = error {
        record["error"] = error;
    }
    let dir = home.join("logs");
    let written = std::fs::create_dir_all(&dir).and_then(|()| {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(format!("desktop-{}.jsonl", &ts[..10])))?;
        file.write_all(format!("{record}\n").as_bytes())
    });
    if let Err(e) = written {
        // Not through `log`, which would come back here.
        eprintln!("[nerve] writing the desktop log: {e}");
    }
}

/// The level and component of a record that belongs in the file.
fn kept(level: log::Level, target: &str) -> Option<(&'static str, &str)> {
    let step = STEPS.contains(&target);
    let level = match level {
        log::Level::Error if target.starts_with("nerve") => "error",
        log::Level::Warn if target.starts_with("nerve") => "warn",
        log::Level::Info if step => "info",
        _ => return None,
    };
    Some((level, target.rsplit("::").next().unwrap_or(target)))
}

/// A logger that also writes the desktop log.
pub struct Desktop<L>(pub L);

impl<L: log::Log> log::Log for Desktop<L> {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        self.0.enabled(metadata) || kept(metadata.level(), metadata.target()).is_some()
    }

    fn log(&self, record: &log::Record) {
        self.0.log(record);
        let Some(sink) = SINK.get().filter(|s| s.enabled) else {
            return;
        };
        let message = record.args().to_string();
        if let Some((level, component)) = kept(record.level(), record.target())
            && !message.is_empty()
        {
            append(&sink.home, level, component, &message, None);
        }
    }

    fn flush(&self) {
        self.0.flush()
    }
}

#[cfg(test)]
#[path = "tests/logs.rs"]
mod tests;
