//! Editors and terminals outlive the server and share nothing with it.

use std::process::{Command, Stdio};

/// Returns once the OS has accepted the launch. The child has its own session
/// and null stdio, and is reaped in the background.
pub fn launch_detached(mut command: Command, windows_hide: bool) -> std::io::Result<()> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let _ = windows_hide;
        // SAFETY: setsid is async-signal-safe and touches no memory of the parent.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // Windows ignores `CREATE_NO_WINDOW` beside `DETACHED_PROCESS`, and a
        // detached script would open a window for each program it runs.
        let console = if windows_hide {
            CREATE_NO_WINDOW
        } else {
            DETACHED_PROCESS
        };
        command.creation_flags(CREATE_NEW_PROCESS_GROUP | console);
    }
    // Dropping a Tokio child leaves it running and reaps it once it exits.
    tokio::process::Command::from(command).spawn().map(drop)
}

#[cfg(test)]
#[path = "tests/launch.rs"]
mod tests;
