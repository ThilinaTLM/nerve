//! What this process costs the machine, where the system has no file that says it.

/// Resident and virtual bytes of this process.
pub fn task_memory() -> Option<(u64, u64)> {
    let size = size_of::<libc::proc_taskinfo>() as libc::c_int;
    // SAFETY: `proc_pidinfo` writes at most `size` bytes into the plain struct.
    let info = unsafe {
        let mut info: libc::proc_taskinfo = std::mem::zeroed();
        let written = libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTASKINFO,
            0,
            (&raw mut info).cast(),
            size,
        );
        if written != size {
            return None;
        }
        info
    };
    Some((info.pti_resident_size, info.pti_virtual_size))
}
