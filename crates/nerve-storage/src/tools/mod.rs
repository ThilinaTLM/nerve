//! What the maintenance subcommands of the server do to a home. None of them starts a
//! server, and each takes the home lock without waiting.

mod copy;
mod offline;
mod rehearse;

pub use copy::copy_home;
pub use offline::{Offline, migrate_offline};
pub use rehearse::{Corruption, Rehearsal, RehearseOptions, rehearse, write_baseline};

use std::io;
use std::path::Path;

/// `false` only when nothing is at `path`; a dangling link counts as something.
fn occupied(path: &Path) -> io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
