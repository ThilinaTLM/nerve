//! The desktop's records in `<home>/logs/desktop-YYYY-MM-DD.jsonl`: its warnings
//! and errors, the daemon supervisor's steps, the start-up times and every
//! panic. `logs` is among the entries a fresh home may hold.

use std::path::Path;

use nerve_log::{FileLog, Record};
use serde_json::Map;
use tracing::Level;

pub static FILE: FileLog = FileLog::new(
    "desktop",
    &[
        "nerve_gpui",
        "nerve::startup",
        "nerve_client::daemon",
        "nerve_client::supervisor",
    ],
);

/// Starts writing to `home`'s log, and records panics there.
pub fn open(home: &Path) {
    FILE.open(home);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let message = info.payload_as_str().unwrap_or("panic without a message");
        let place = info.location().map(ToString::to_string).unwrap_or_default();
        let stack = std::backtrace::Backtrace::force_capture().to_string();
        FILE.write(Record {
            level: Level::ERROR,
            target: "panic".into(),
            message: format!("The desktop client panicked: {message}"),
            fields: Map::from_iter([
                ("at".to_owned(), place.into()),
                ("stack".to_owned(), stack.into()),
            ]),
        });
    }));
}
