//! Whether the process recorded in a lock or lease can still be running.

/// Covers uptime rounding and small clock corrections.
const CLOCK_SLACK_MS: i64 = 10_000;

/// What signalling a process with signal 0 says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Delivered,
    /// The process exists and belongs to someone else.
    NotPermitted,
    Failed,
}

pub fn signal(pid: f64) -> Signal {
    as_pid(pid).map_or(Signal::Failed, platform::signal)
}

fn as_pid(pid: f64) -> Option<u32> {
    (pid.fract() == 0.0 && pid > 0.0 && pid <= f64::from(i32::MAX)).then_some(pid as u32)
}

/// Whether a signal's answer leaves room for the writer of a home's records. Windows refuses
/// access only to another account's process or a protected one, and the daemon is the user's.
pub fn may_be_owner(signal: Signal) -> bool {
    match signal {
        Signal::Delivered => true,
        Signal::NotPermitted => !cfg!(windows),
        Signal::Failed => false,
    }
}

/// The process that has `pid` now started after it wrote a record at `timestamp`, so another
/// one wrote it and the pid was used again. Known on Windows and macOS only. On Windows the
/// boot time does not show this after a shutdown with Fast Startup, which keeps the uptime.
pub fn started_after(pid: f64, timestamp: &str) -> bool {
    as_pid(pid)
        .and_then(platform::started_ms)
        .is_some_and(|started| later_than_record(started, timestamp))
}

fn later_than_record(started_ms: i64, timestamp: &str) -> bool {
    crate::time::epoch_ms(timestamp).is_some_and(|recorded| started_ms > recorded + CLOCK_SLACK_MS)
}

/// Written before the current boot: that process is gone even if its pid is in use again,
/// as login-time pids often are after an unclean reboot.
pub fn recorded_before_boot(timestamp: &str) -> bool {
    let Some(uptime) = platform::uptime_ms() else {
        return false;
    };
    crate::time::epoch_ms(timestamp)
        .is_some_and(|recorded| recorded < crate::time::now_ms() - uptime - CLOCK_SLACK_MS)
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

    #[cfg(target_os = "macos")]
    pub fn started_ms(pid: u32) -> Option<i64> {
        // SAFETY: `proc_bsdinfo` is plain data, for which zero is a value.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        // SAFETY: `info` is a valid place of `size` bytes for the result.
        let read = unsafe {
            libc::proc_pidinfo(
                pid as libc::c_int,
                libc::PROC_PIDTBSDINFO,
                0,
                std::ptr::from_mut(&mut info).cast(),
                size,
            )
        };
        (read == size)
            .then(|| info.pbi_start_tvsec as i64 * 1000 + info.pbi_start_tvusec as i64 / 1000)
    }

    #[cfg(not(target_os = "macos"))]
    pub fn started_ms(_pid: u32) -> Option<i64> {
        None
    }
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, FILETIME, GetLastError, STILL_ACTIVE,
    };
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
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

    pub fn started_ms(pid: u32) -> Option<i64> {
        /// 100 ns intervals between 1601, where `FILETIME` starts, and 1970.
        const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
        const ZERO: FILETIME = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut created, mut exited, mut kernel, mut user) = (ZERO, ZERO, ZERO, ZERO);
        // SAFETY: the handle is checked and closed; the times are valid places for the result.
        let read = unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let read =
                GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) != 0;
            CloseHandle(process);
            read
        };
        let ticks = (i64::from(created.dwHighDateTime) << 32) | i64::from(created.dwLowDateTime);
        read.then(|| (ticks - UNIX_EPOCH_TICKS) / 10_000)
    }
}

#[cfg(test)]
#[path = "tests/process.rs"]
mod tests;
