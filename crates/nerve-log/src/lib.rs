//! How every Nerve program logs. Code logs with `tracing`; dependencies that use
//! `log` arrive through a bridge. A program calls [`install`] once with its
//! layers: [`printed`] for a terminal and [`FileLog`] for a file of the home.

#[cfg(not(target_family = "wasm"))]
mod file;
#[cfg(not(target_family = "wasm"))]
mod printed;
mod record;

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{Layer, Registry};

#[cfg(not(target_family = "wasm"))]
pub use file::{FileLog, prune};
#[cfg(not(target_family = "wasm"))]
pub use printed::{Stream, printed};
pub use record::Record;

pub type BoxedLayer = Box<dyn Layer<Registry> + Send + Sync>;

/// Sends the process's events to `layers`. Does nothing when a logger is
/// installed already.
///
/// Give every layer a filter with a level: one without makes each trace record
/// of every dependency be built and offered to it.
pub fn install(layers: Vec<BoxedLayer>) {
    let _ = tracing_subscriber::registry().with(layers).try_init();
}

/// A layer that hands `write` each record at `level` or above that `keep`
/// accepts by its level and target.
pub fn records(
    level: tracing::Level,
    keep: impl Fn(&tracing::Level, &str) -> bool + Send + Sync + 'static,
    write: impl Fn(Record) + Send + Sync + 'static,
) -> BoxedLayer {
    let filter = tracing_subscriber::filter::filter_fn(move |metadata| {
        *metadata.level() <= level && keep(metadata.level(), metadata.target())
    })
    .with_max_level_hint(level);
    record::Records(write).with_filter(filter).boxed()
}

/// Whether a record comes from Nerve's own code.
pub fn is_nerve(target: &str) -> bool {
    target.starts_with("nerve")
}

#[cfg(test)]
#[path = "tests/lib.rs"]
mod tests;
