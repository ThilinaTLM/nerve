//! Real paths as Node gives them.

use std::io;
use std::path::{Path, PathBuf};

/// `realpathSync`: `canonicalize` without the `\\?\` prefix that it adds on Windows, which
/// Git and other programs refuse. A path that needs the prefix (too long, a reserved
/// name) keeps it.
pub fn realpath(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    dunce::canonicalize(path)
}

/// The same for a path that `tokio::fs::canonicalize` returned.
pub fn plain(path: PathBuf) -> PathBuf {
    dunce::simplified(&path).to_path_buf()
}

/// [`realpath`] as a method.
pub trait RealPath {
    fn realpath(&self) -> io::Result<PathBuf>;
}

impl RealPath for Path {
    fn realpath(&self) -> io::Result<PathBuf> {
        realpath(self)
    }
}
