//! Where the server's log lines go: standard output and a file of the home.

use nerve_log::{FileLog, Stream, install, printed};

/// Warnings and errors in `logs/application-YYYY-MM-DD.jsonl`, once the home is ready.
pub static FILE: FileLog = FileLog::new("application", &[]);

/// Prints `tracing` events on stdout, for the daemon and for commands whose stdout is not
/// data, and stores Nerve's own problems in [`FILE`].
pub fn init() {
    install(vec![printed(Stream::Stdout, "info"), FILE.layer()]);
}
