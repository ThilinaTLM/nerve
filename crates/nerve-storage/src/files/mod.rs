//! Atomic writes, with one queue per path.

mod json;
mod queue;
mod rename;

use std::fs::{self, File, OpenOptions};
use std::future::Future;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub use json::{
    append_json_lines, atomic_write_json, read_json, read_json_lines, read_json_lines_tail,
    read_text_consistent, rewrite_json_lines, visit_json_lines_reverse,
};
pub use queue::with_path_lock;
pub use rename::{is_retriable_rename_error, rename_with_retry, rename_with_retry_blocking};

/// How far a write is made durable before it is reported done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Durability {
    /// No fsync. Rebuildable caches and indexes.
    None,
    /// Fsync the temporary file before the rename.
    #[default]
    File,
    /// Also fsync the parent directory, so the rename survives power loss. Configuration,
    /// credentials and tokens.
    Directory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectorySync {
    Synchronized,
    /// The platform or file system cannot sync a directory.
    Unsupported,
}

/// `mode` applies at creation and is reduced by the umask, as in Node.
#[derive(Debug, Clone, Copy, Default)]
pub struct WriteOptions {
    pub mode: Option<u32>,
    pub durability: Durability,
}

impl WriteOptions {
    pub fn private() -> Self {
        WriteOptions {
            mode: Some(0o600),
            durability: Durability::Directory,
        }
    }
}

/// Replaces `path` with `bytes`. The write is queued at the call, runs even if the returned
/// future is dropped, and replaces a symlink with a regular file. The result is `Some` only
/// for [`Durability::Directory`].
pub fn atomic_write(
    path: &Path,
    bytes: Vec<u8>,
    options: WriteOptions,
) -> impl Future<Output = io::Result<Option<DirectorySync>>> + Send + 'static + use<> {
    atomic_replace(
        path,
        move |_| Ok(options),
        move |file| file.write_all(&bytes),
    )
}

/// [`atomic_write`] for content that is streamed, or whose mode depends on the file that is
/// there: `prepare` runs when the write's turn comes.
pub fn atomic_replace<P, W>(
    path: &Path,
    prepare: P,
    write: W,
) -> impl Future<Output = io::Result<Option<DirectorySync>>> + Send + 'static + use<P, W>
where
    P: FnOnce(&Path) -> io::Result<WriteOptions> + Send + 'static,
    W: FnOnce(&mut File) -> io::Result<()> + Send + 'static,
{
    queue::spawn_blocking_in_turn(path, move |resolved| {
        let options = prepare(resolved)?;
        create_parent(resolved, None)?;
        replace(resolved, options, write, rename_with_retry_blocking)
    })
}

/// Runs blocking work in the queue of `path`, for a read-modify-write.
pub(crate) fn in_turn<T: Send + 'static, W>(
    path: &Path,
    work: W,
) -> impl Future<Output = io::Result<T>> + Send + 'static + use<T, W>
where
    W: FnOnce(&Path) -> T + Send + 'static,
{
    queue::spawn_blocking_in_turn(path, |resolved| Ok(work(resolved)))
}

/// [`atomic_write`] for a caller that is already in the queue of `path`.
pub(crate) fn replace_now(
    path: &Path,
    bytes: &[u8],
    options: WriteOptions,
    directory_mode: u32,
) -> io::Result<()> {
    create_parent(path, Some(directory_mode))?;
    replace(
        path,
        options,
        |file| file.write_all(bytes),
        rename_with_retry_blocking,
    )?;
    Ok(())
}

/// For crash and shutdown paths, which cannot wait: no queue and no rename retry, and the
/// directory is not synced.
pub fn atomic_write_blocking(
    path: &Path,
    bytes: &[u8],
    options: WriteOptions,
    directory_mode: Option<u32>,
) -> io::Result<()> {
    let resolved = queue::resolve(path);
    create_parent(&resolved, directory_mode)?;
    let options = WriteOptions {
        durability: match options.durability {
            Durability::None => Durability::None,
            Durability::File | Durability::Directory => Durability::File,
        },
        ..options
    };
    replace(
        &resolved,
        options,
        |file| file.write_all(bytes),
        |from, to| fs::rename(from, to),
    )?;
    Ok(())
}

/// Publishes a complete file only if none exists, so a crash never leaves a partial one. An
/// existing file is left as it is.
pub fn create_if_missing(
    path: &Path,
    bytes: Vec<u8>,
    mode: Option<u32>,
) -> impl Future<Output = io::Result<()>> + Send + 'static + use<> {
    queue::spawn_blocking_in_turn(path, move |resolved| {
        create_if_missing_now(resolved, &bytes, mode, None)
    })
}

/// [`create_if_missing`] for blocking code. Safe against a concurrent creator.
pub(crate) fn create_if_missing_now(
    path: &Path,
    bytes: &[u8],
    mode: Option<u32>,
    directory_mode: Option<u32>,
) -> io::Result<()> {
    if path_exists(path)? {
        return Ok(());
    }
    create_parent(path, directory_mode)?;
    let temporary = temporary_path(path);
    let result = publish_new(&temporary, path, bytes, mode);
    let _ = fs::remove_file(&temporary);
    result
}

fn publish_new(temporary: &Path, target: &Path, bytes: &[u8], mode: Option<u32>) -> io::Result<()> {
    let mut file = create_exclusive(temporary, mode)?;
    file.write_all(bytes)?;
    if let Some(mode) = mode {
        set_file_mode(&file, mode)?;
    }
    file.sync_all()?;
    drop(file);
    // Unlike rename, link refuses to replace an existing file.
    match fs::hard_link(temporary, target) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
        // The file system has no hard links.
        Err(_) => rename_with_retry_blocking(temporary, target)?,
    }
    synchronize_directory(target)?;
    Ok(())
}

fn replace(
    target: &Path,
    options: WriteOptions,
    write: impl FnOnce(&mut File) -> io::Result<()>,
    rename: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<Option<DirectorySync>> {
    let temporary = temporary_path(target);
    let mut file = create_exclusive(&temporary, options.mode)?;
    let replaced = (|| {
        write(&mut file)?;
        if options.durability != Durability::None {
            file.sync_all()?;
        }
        // Windows cannot rename an open file.
        drop(file);
        rename(&temporary, target)
    })();
    if let Err(error) = replaced {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    if options.durability == Durability::Directory {
        return synchronize_directory(target).map(Some);
    }
    Ok(None)
}

/// `.<name>.<pid>.<ms>.<counter>.<8 hex>.tmp` beside the target.
fn temporary_path(target: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let mut random = [0_u8; 4];
    crate::random::fill(&mut random);
    let mut name = std::ffi::OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(format!(
        ".{}.{millis}.{counter}.{:08x}.tmp",
        std::process::id(),
        u32::from_be_bytes(random)
    ));
    target.with_file_name(name)
}

fn create_exclusive(path: &Path, mode: Option<u32>) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    set_open_mode(&mut options, mode);
    options.open(path)
}

pub(crate) fn set_open_mode(options: &mut OpenOptions, mode: Option<u32>) {
    #[cfg(unix)]
    if let Some(mode) = mode {
        std::os::unix::fs::OpenOptionsExt::mode(options, mode);
    }
    #[cfg(not(unix))]
    let _ = (options, mode);
}

fn set_file_mode(file: &File, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    return file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(mode));
    #[cfg(not(unix))]
    {
        let _ = (file, mode);
        Ok(())
    }
}

/// Sets the mode of an existing file or directory. Windows has no POSIX modes.
pub fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    return fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(mode));
    #[cfg(not(unix))]
    {
        let _ = mode;
        fs::metadata(path).map(drop)
    }
}

/// Creates the directory and its parents with `mode`, then repairs the mode of the
/// directory itself. A file system that refuses `chmod` is accepted.
pub fn ensure_dir(path: &Path, mode: u32) -> io::Result<()> {
    create_directories(path, Some(mode))?;
    let _ = set_mode(path, mode);
    Ok(())
}

/// [`ensure_dir`] with mode 0700.
pub fn ensure_private_dir(path: &Path) -> io::Result<()> {
    ensure_dir(path, 0o700)
}

pub(crate) fn create_directories(path: &Path, mode: Option<u32>) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    if let Some(mode) = mode {
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    builder.create(path)
}

fn create_parent(target: &Path, mode: Option<u32>) -> io::Result<()> {
    match target.parent() {
        Some(parent) => create_directories(parent, mode),
        None => Ok(()),
    }
}

/// `false` only when the path is missing: unreadable is an error, never "empty".
pub fn path_exists(path: &Path) -> io::Result<bool> {
    match fs::metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Fsyncs the parent directory of `path`, which makes a rename durable.
pub fn synchronize_directory(path: &Path) -> io::Result<DirectorySync> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    match File::open(parent).and_then(|directory| directory.sync_all()) {
        Ok(()) => Ok(DirectorySync::Synchronized),
        Err(error) if directory_sync_unsupported(&error) => Ok(DirectorySync::Unsupported),
        Err(error) => Err(error),
    }
}

fn directory_sync_unsupported(error: &io::Error) -> bool {
    #[cfg(unix)]
    {
        matches!(
            error.raw_os_error(),
            Some(libc::EINVAL) | Some(libc::EOPNOTSUPP)
        ) || error.raw_os_error() == Some(libc::ENOTSUP)
    }
    #[cfg(windows)]
    {
        // Opening a directory as a file is refused.
        matches!(
            error.kind(),
            io::ErrorKind::PermissionDenied
                | io::ErrorKind::InvalidInput
                | io::ErrorKind::Unsupported
                | io::ErrorKind::IsADirectory
        )
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
