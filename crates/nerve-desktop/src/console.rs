//! The terminal of a Windows GUI program. It is built without a console of its own, so
//! that no console window opens beside the app, and takes the parent's when there is one:
//! `--help`, errors and logs show there, and Ctrl+C there ends the app.

use std::os::windows::io::IntoRawHandle as _;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_UNKNOWN, GetFileType};
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    SetStdHandle,
};

/// Call first, before anything writes.
pub fn attach_parent() {
    let kinds = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
    // SAFETY: the call only reads the process's own table. Read before attaching, which
    // may replace what the parent passed (a file or a pipe it redirected to).
    let passed: [HANDLE; 2] = kinds.map(|kind| unsafe { GetStdHandle(kind) });
    // SAFETY: fails without harm when the parent has no console (a shortcut, Explorer).
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
        return;
    }
    for (kind, handle) in kinds.into_iter().zip(passed) {
        // SAFETY: any value may be asked for its type; a stale one is `UNKNOWN`.
        let usable = unsafe { GetFileType(handle) } != FILE_TYPE_UNKNOWN;
        let handle = if usable {
            handle
        } else {
            let console = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open("CONOUT$");
            match console {
                // Kept open for as long as the process.
                Ok(console) => console.into_raw_handle(),
                Err(_) => continue,
            }
        };
        // SAFETY: `handle` stays open for as long as the process.
        unsafe { SetStdHandle(kind, handle) };
    }
}
