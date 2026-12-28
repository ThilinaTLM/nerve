//! A console program in a new window, with that window's input and output.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::Threading::{
    CREATE_NEW_CONSOLE, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW,
};

fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Starts `program` in `directory`. `args` are fixed switches, passed as they are:
/// no text from a project may be one.
pub(super) fn open(program: &Path, args: &[String], directory: Option<&Path>) -> io::Result<()> {
    let name = wide(program);
    let mut line = vec![u16::from(b'"')];
    line.extend(program.as_os_str().encode_wide());
    line.push(u16::from(b'"'));
    for arg in args {
        line.push(u16::from(b' '));
        line.extend(arg.encode_utf16());
    }
    line.push(0);
    let directory = directory.map(wide);
    let directory = directory.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: every pointer is NUL-terminated or a struct that outlives the call.
    // No handle is inherited, so the program gets those of its new console.
    let started = unsafe {
        // A daemon in its own process group ignores Ctrl+C, which the program
        // would inherit.
        SetConsoleCtrlHandler(None, 0);
        CreateProcessW(
            name.as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NEW_CONSOLE,
            std::ptr::null(),
            directory,
            &startup,
            &mut process,
        )
    };
    if started == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: both handles were just returned and are not used again.
    unsafe {
        CloseHandle(process.hProcess);
        CloseHandle(process.hThread);
    }
    Ok(())
}
