//! The lines a person reads in a terminal.

use std::io::IsTerminal;

use tracing_subscriber::fmt::writer::BoxMakeWriter;
use tracing_subscriber::{EnvFilter, Layer};

use crate::BoxedLayer;

const VARIABLE: &str = "NERVE_LOG";

#[derive(Clone, Copy)]
pub enum Stream {
    Stdout,
    Stderr,
}

/// Prints events. `NERVE_LOG` replaces `default`; both have `RUST_LOG`'s syntax.
/// Writing to a closed pipe is ignored.
pub fn printed(stream: Stream, default: &str) -> BoxedLayer {
    let (filter, problem) = filter(std::env::var(VARIABLE).ok().as_deref(), default);
    if let Some(problem) = problem {
        // No logger is installed yet.
        eprintln!("[nerve] {problem}");
    }
    let (writer, terminal) = match stream {
        Stream::Stdout => (
            BoxMakeWriter::new(std::io::stdout),
            std::io::stdout().is_terminal(),
        ),
        Stream::Stderr => (
            BoxMakeWriter::new(std::io::stderr),
            std::io::stderr().is_terminal(),
        ),
    };
    tracing_subscriber::fmt::layer()
        .with_ansi(terminal && std::env::var_os("NO_COLOR").is_none() && colours())
        .with_writer(writer)
        // It would report a closed stream on standard error, which may be the closed one.
        .log_internal_errors(false)
        .with_filter(filter)
        .boxed()
}

/// Whether the terminal can show colours. The classic Windows console prints
/// the codes as text until a program turns them on.
fn colours() -> bool {
    #[cfg(windows)]
    return nu_ansi_term::enable_ansi_support().is_ok();
    #[cfg(not(windows))]
    true
}

/// The filter to use, and what is wrong with `variable` when it is not used.
fn filter(variable: Option<&str>, default: &str) -> (EnvFilter, Option<String>) {
    let Some(value) = variable.filter(|value| !value.trim().is_empty()) else {
        return (default.into(), None);
    };
    match value.parse() {
        Ok(filter) => (filter, None),
        Err(error) => (
            default.into(),
            Some(format!("ignoring {VARIABLE}={value:?}: {error}")),
        ),
    }
}

#[cfg(test)]
#[path = "tests/printed.rs"]
mod tests;
