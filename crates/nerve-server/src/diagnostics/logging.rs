//! The one place that decides how log lines look and where they are printed.

use std::io::IsTerminal;

use tracing_subscriber::Layer;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use super::layer::{ApplicationLogLayer, LogSink};

/// Prints `tracing` events on stdout, for the daemon and for commands whose stdout is not
/// data. `NERVE_LOG` filters as `RUST_LOG` would. Writing to a closed pipe is ignored.
pub fn init(sink: LogSink) {
    let printed = tracing_subscriber::fmt::layer()
        .with_ansi(std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none())
        .with_writer(std::io::stdout)
        .with_filter(
            tracing_subscriber::EnvFilter::try_from_env("NERVE_LOG")
                .unwrap_or_else(|_| "info".into()),
        );
    tracing_subscriber::registry()
        .with(printed)
        .with(ApplicationLogLayer(sink))
        .init();
}
