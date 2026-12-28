//! Where the server's log lines go: standard output and the application log.

use nerve_log::{Stream, install, printed};

use super::layer::{LogSink, application_log};

/// Prints `tracing` events on stdout, for the daemon and for commands whose stdout is not
/// data, and stores Nerve's own in `sink`.
pub fn init(sink: LogSink) {
    install(vec![printed(Stream::Stdout, "info"), application_log(sink)]);
}
