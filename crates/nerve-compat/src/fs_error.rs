//! The messages of Node's file system errors, which models read and projections match.

use std::io::{Error, ErrorKind};

/// `error.message` of a failed `fs` call, for example
/// `ENOENT: no such file or directory, open '/x'`. `path` is absent for calls on a file
/// handle (`read`, `write`); `dest` is the second path of `rename`, `link` and `symlink`.
pub fn node_fs_error(
    error: &Error,
    syscall: &str,
    path: Option<&str>,
    dest: Option<&str>,
) -> String {
    let mut message = match node_error(error) {
        Some((code, text)) => format!("{code}: {text}, {syscall}"),
        None => {
            // libuv prints the negated errno for codes it has no name for.
            let code = -error.raw_os_error().unwrap_or(4094);
            format!("Unknown system error {code}: Unknown system error {code}, {syscall}")
        }
    };
    if let Some(path) = path {
        message.push_str(&format!(" '{path}'"));
    }
    if let Some(dest) = dest {
        message.push_str(&format!(" -> '{dest}'"));
    }
    message
}

/// `error.code` and the text libuv has for it; `None` for errors libuv does not name.
pub fn node_error(error: &Error) -> Option<(&'static str, &'static str)> {
    #[cfg(unix)]
    if let Some(errno) = error.raw_os_error() {
        return from_errno(errno);
    }
    from_kind(error.kind())
}

macro_rules! table {
    ($($errno:ident $($kind:ident)? => $text:literal,)*) => {
        #[cfg(unix)]
        fn from_errno(errno: i32) -> Option<(&'static str, &'static str)> {
            $(if errno == libc::$errno {
                return Some((stringify!($errno), $text));
            })*
            None
        }

        fn from_kind(kind: ErrorKind) -> Option<(&'static str, &'static str)> {
            $($(if kind == ErrorKind::$kind {
                return Some((stringify!($errno), $text));
            })?)*
            None
        }

        /// Every code this module names, for tests against Node.
        pub const CODES: &[(&str, &str)] = &[$((stringify!($errno), $text),)*];
    };
}

// Where two codes share a kind (Windows has no errno here), the first one wins.
table! {
    ENOENT NotFound => "no such file or directory",
    EACCES PermissionDenied => "permission denied",
    EPERM => "operation not permitted",
    EEXIST AlreadyExists => "file already exists",
    ENOTDIR NotADirectory => "not a directory",
    EISDIR IsADirectory => "illegal operation on a directory",
    ENOTEMPTY DirectoryNotEmpty => "directory not empty",
    EROFS ReadOnlyFilesystem => "read-only file system",
    ENOSPC StorageFull => "no space left on device",
    ENAMETOOLONG InvalidFilename => "name too long",
    EBUSY ResourceBusy => "resource busy or locked",
    ELOOP => "too many symbolic links encountered",
    EINVAL InvalidInput => "invalid argument",
    EIO => "i/o error",
    EMFILE => "too many open files",
    ENFILE => "file table overflow",
    EBADF => "bad file descriptor",
    EAGAIN WouldBlock => "resource temporarily unavailable",
    EXDEV CrossesDevices => "cross-device link not permitted",
    EPIPE BrokenPipe => "broken pipe",
    ENXIO => "no such device or address",
    ENODEV => "no such device",
    EFBIG FileTooLarge => "file too large",
    ETXTBSY ExecutableFileBusy => "text file is busy",
    ENOMEM OutOfMemory => "not enough memory",
    EINTR Interrupted => "interrupted system call",
}
