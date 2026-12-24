//! Rename that waits out Windows scanners which hold a handle for a moment.

use std::io;
use std::path::Path;
use std::time::Duration;

const ATTEMPTS: u32 = 8;
const FIRST_DELAY: Duration = Duration::from_millis(10);

/// `EPERM`, `EACCES` or `EBUSY`, on every platform.
pub fn is_retriable_rename_error(error: &io::Error) -> bool {
    let Some(code) = error.raw_os_error() else {
        return false;
    };
    #[cfg(unix)]
    return matches!(code, libc::EPERM | libc::EACCES | libc::EBUSY);
    // Access denied, sharing violation, lock violation.
    #[cfg(windows)]
    return matches!(code, 5 | 32 | 33);
}

/// Eight attempts, waiting 10 ms and doubling.
pub fn rename_with_retry_blocking(from: &Path, to: &Path) -> io::Result<()> {
    retry(|| std::fs::rename(from, to), std::thread::sleep)
}

pub async fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (from.to_path_buf(), to.to_path_buf());
    tokio::task::spawn_blocking(move || rename_with_retry_blocking(&from, &to))
        .await
        .map_err(io::Error::other)?
}

pub(super) fn retry(
    mut rename: impl FnMut() -> io::Result<()>,
    mut wait: impl FnMut(Duration),
) -> io::Result<()> {
    let mut attempt = 0;
    loop {
        match rename() {
            Err(error) if is_retriable_rename_error(&error) && attempt + 1 < ATTEMPTS => {
                wait(FIRST_DELAY * 2_u32.pow(attempt));
                attempt += 1;
            }
            result => return result,
        }
    }
}
