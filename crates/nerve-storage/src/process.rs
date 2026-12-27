//! Whether the process recorded in a lock or lease can still be running.

/// Covers uptime rounding and small clock corrections around boot.
const BOOT_TIME_SLACK_MS: i64 = 10_000;

/// What signalling a process with signal 0 says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Delivered,
    /// The process exists and belongs to someone else.
    NotPermitted,
    Failed,
}

pub fn signal(pid: f64) -> Signal {
    if pid.fract() != 0.0 || pid <= 0.0 || pid > f64::from(i32::MAX) {
        return Signal::Failed;
    }
    platform::signal(pid as u32)
}

/// Written before the current boot: that process is gone even if its pid is in use again,
/// as login-time pids often are after an unclean reboot.
pub fn recorded_before_boot(timestamp: &str) -> bool {
    let Some(uptime) = platform::uptime_ms() else {
        return false;
    };
    crate::time::epoch_ms(timestamp)
        .is_some_and(|recorded| recorded < crate::time::now_ms() - uptime - BOOT_TIME_SLACK_MS)
}

#[cfg(unix)]
mod platform {
    use super::Signal;

    pub fn signal(pid: u32) -> Signal {
        // SAFETY: signal 0 delivers nothing; it only checks the process.
        if unsafe { libc::kill(pid as libc::pid_t, 0) } == 0 {
            return Signal::Delivered;
        }
        match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::EPERM) => Signal::NotPermitted,
            _ => Signal::Failed,
        }
    }

    /// Includes the time asleep, as Node's `os.uptime` does.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[allow(clippy::unnecessary_cast)] // The fields are 32 bits on 32-bit targets.
    pub fn uptime_ms() -> Option<i64> {
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `time` is a valid place for the result.
        let status = unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut time) };
        (status == 0).then(|| time.tv_sec as i64 * 1000 + time.tv_nsec as i64 / 1_000_000)
    }

    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    #[allow(clippy::unnecessary_cast)]
    pub fn uptime_ms() -> Option<i64> {
        let mut boot = libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        };
        let mut size = std::mem::size_of::<libc::timeval>();
        let mut name = [libc::CTL_KERN, libc::KERN_BOOTTIME];
        // SAFETY: `boot` is a timeval and `size` holds its size.
        let status = unsafe {
            libc::sysctl(
                name.as_mut_ptr(),
                2,
                std::ptr::from_mut(&mut boot).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (status == 0).then(|| crate::time::now_ms() - boot.tv_sec as i64 * 1000)
    }
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, GetLastError, STILL_ACTIVE,
    };
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    use super::Signal;

    pub fn signal(pid: u32) -> Signal {
        // SAFETY: the handle is checked and closed; `code` is a valid place for the result.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return if GetLastError() == ERROR_ACCESS_DENIED {
                    Signal::NotPermitted
                } else {
                    Signal::Failed
                };
            }
            let mut code = 0;
            let running =
                GetExitCodeProcess(process, &mut code) != 0 && code == STILL_ACTIVE as u32;
            CloseHandle(process);
            if running {
                Signal::Delivered
            } else {
                Signal::Failed
            }
        }
    }

    pub fn uptime_ms() -> Option<i64> {
        // SAFETY: the call has no preconditions.
        Some(unsafe { GetTickCount64() } as i64)
    }
}
