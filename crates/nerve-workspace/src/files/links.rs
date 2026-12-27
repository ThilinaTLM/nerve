//! Symbolic links and, on Windows, junctions: removed and copied as links.

use std::fs::Metadata;
use std::io;
use std::path::Path;

#[cfg(windows)]
use windows_sys::Win32::System::IO::DeviceIoControl;

/// Whether the entry is a link that Windows treats as a directory, so that only
/// `remove_dir` removes it. `info` comes from `symlink_metadata`.
pub fn is_directory_link(info: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        info.file_type().is_symlink_dir()
    }
    #[cfg(not(windows))]
    {
        let _ = info;
        false
    }
}

/// A link at `target` to what the link `source` points at.
#[cfg(unix)]
pub fn copy_link(source: &Path, _info: &Metadata, target: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(std::fs::read_link(source)?, target)
}

/// A link at `target` to what the link or junction `source` points at. Without the
/// privilege for symbolic links, a directory becomes a junction.
#[cfg(windows)]
pub fn copy_link(source: &Path, info: &Metadata, target: &Path) -> io::Result<()> {
    const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;
    let link = std::fs::read_link(source)?;
    let directory = is_directory_link(info);
    let made = if directory {
        std::os::windows::fs::symlink_dir(&link, target)
    } else {
        std::os::windows::fs::symlink_file(&link, target)
    };
    match made {
        Err(error) if error.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD) => {
            if !directory {
                return Err(io::Error::other(
                    "copying a file link needs Windows Developer Mode",
                ));
            }
            let parent = source.parent().unwrap_or(source);
            let absolute = super::resolve(parent, &link.to_string_lossy());
            create_junction(&nerve_compat::path::plain(absolute), target)
        }
        made => made,
    }
}

#[cfg(windows)]
fn create_junction(to: &Path, at: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;

    let wide: Vec<u16> = to.as_os_str().encode_wide().collect();
    let data = mount_point(&wide).ok_or_else(|| {
        io::Error::other("a junction can only point at a folder on a local drive")
    })?;
    std::fs::create_dir(at)?;
    let set = || {
        let directory = std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(at)?;
        let mut returned = 0;
        // SAFETY: the handle stays open for the call, and `data` is a complete
        // reparse buffer of the given length.
        let done = unsafe {
            DeviceIoControl(
                directory.as_raw_handle(),
                FSCTL_SET_REPARSE_POINT,
                data.as_ptr().cast(),
                data.len() as u32,
                std::ptr::null_mut(),
                0,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    };
    let done = set();
    if done.is_err() {
        let _ = std::fs::remove_dir(at);
    }
    done
}

/// The `REPARSE_DATA_BUFFER` of a junction to `target`, an absolute path on a
/// drive (`C:\\…`); `None` for any other path.
#[cfg(any(windows, test))]
fn mount_point(target: &[u16]) -> Option<Vec<u8>> {
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
    const MAXIMUM_DATA: usize = 16 * 1024 - 8;
    let drive = matches!(target, [letter, colon, separator, ..]
        if u8::try_from(*letter).is_ok_and(|c| c.is_ascii_alphabetic())
            && *colon == u16::from(b':') && *separator == u16::from(b'\\'));
    if !drive {
        return None;
    }
    let substitute: Vec<u16> = r"\??\"
        .encode_utf16()
        .chain(target.iter().copied())
        .collect();
    let (substitute_bytes, print_bytes) = (substitute.len() * 2, target.len() * 2);
    // Four offsets and lengths, then both names with their NULs.
    let length = 8 + substitute_bytes + 2 + print_bytes + 2;
    if length > MAXIMUM_DATA {
        return None;
    }
    let mut data = Vec::with_capacity(8 + length);
    data.extend(IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    for field in [
        length,
        0,
        0,
        substitute_bytes,
        substitute_bytes + 2,
        print_bytes,
    ] {
        data.extend((field as u16).to_le_bytes());
    }
    for unit in substitute.iter().chain([&0]).chain(target).chain([&0]) {
        data.extend(unit.to_le_bytes());
    }
    Some(data)
}

#[cfg(test)]
#[path = "tests/links.rs"]
mod tests;
