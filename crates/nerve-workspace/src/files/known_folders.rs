//! Where Windows keeps the user's folders; OneDrive and policies move them.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, SHGetKnownFolderPath,
};

/// The folder of `desktop`, `documents` or `downloads`.
pub fn known_folder(id: &str) -> Option<PathBuf> {
    let folder = match id {
        "desktop" => FOLDERID_Desktop,
        "documents" => FOLDERID_Documents,
        "downloads" => FOLDERID_Downloads,
        _ => return None,
    };
    let mut path = std::ptr::null_mut();
    // SAFETY: the id and the out pointer are valid; no token means this user.
    let result = unsafe { SHGetKnownFolderPath(&folder, 0, std::ptr::null_mut(), &mut path) };
    let found = (result >= 0 && !path.is_null()).then(|| {
        // SAFETY: on success `path` is a NUL-terminated string.
        let text = unsafe {
            let length = (0..).take_while(|&at| *path.add(at) != 0).count();
            std::slice::from_raw_parts(path, length)
        };
        PathBuf::from(OsString::from_wide(text))
    });
    // SAFETY: the system allocated `path`, also when the call failed.
    unsafe { CoTaskMemFree(path.cast()) };
    found
}
