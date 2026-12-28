use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::sync::{Mutex, OnceLock};

use netstat2::{AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState, get_sockets_info};

use super::TcpListenerInfo;

use tokio::process::{Child, Command};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE,
    JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_BASIC_PROCESS_ID_LIST,
    JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList,
    JobObjectCpuRateControlInformation, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW, CREATE_SUSPENDED, GetExitCodeProcess,
    GetProcessTimes, OpenProcess, OpenThread, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    PROCESS_TERMINATE, ResumeThread, THREAD_SUSPEND_RESUME, TerminateProcess,
};

use crate::process::{
    EnforcementEntry, EnforcementMode, InspectionResult, ManagedTarget, ResourcePolicy,
    TerminationMethod, TerminationResult,
};

const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_INVALID_PARAMETER: i32 = 87;
const STILL_ACTIVE: u32 = 259;

/// The parent job of all low-priority commands, which limits their memory together. It has
/// no CPU limit: a lone command may use the whole machine.
static COMMAND_POOL: OnceLock<OwnedJob> = OnceLock::new();

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe { CloseHandle(self.0) };
        }
    }
}

pub struct OwnedJob(HANDLE);

unsafe impl Send for OwnedJob {}
unsafe impl Sync for OwnedJob {}

impl Drop for OwnedJob {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// Jobs of ended commands that left processes running. Closing a job kills them
/// (`KILL_ON_JOB_CLOSE`), so the handle stays open until they are gone or this process
/// ends, when Windows closes it.
static LEFT_RUNNING: Mutex<Vec<OwnedJob>> = Mutex::new(Vec::new());

/// Keeps `job` while it has processes, and drops the kept ones that have none.
pub fn keep_while_populated(job: OwnedJob) {
    let mut jobs = LEFT_RUNNING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    jobs.push(job);
    jobs.retain(OwnedJob::has_processes);
}

impl OwnedJob {
    fn has_processes(&self) -> bool {
        let mut accounting = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: the handle is owned, and `accounting` has the size that is passed.
        let read = unsafe {
            QueryInformationJobObject(
                self.0,
                JobObjectBasicAccountingInformation,
                (&mut accounting as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                std::ptr::null_mut(),
            )
        };
        // Unknown counts as running: closing would kill.
        read == 0 || accounting.ActiveProcesses > 0
    }

    /// The processes in the job now.
    pub fn process_ids(&self) -> std::io::Result<Vec<u32>> {
        const ERROR_MORE_DATA: i32 = 234;
        // The list is a header and then one `usize` for each process.
        let header = std::mem::offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList)
            / size_of::<usize>();
        let mut room = 64;
        loop {
            let mut buffer = vec![0_usize; header + room];
            // SAFETY: the handle is owned, and `buffer` has the length that is passed.
            let read = unsafe {
                QueryInformationJobObject(
                    self.0,
                    JobObjectBasicProcessIdList,
                    buffer.as_mut_ptr().cast(),
                    size_of_val(buffer.as_slice()) as u32,
                    std::ptr::null_mut(),
                )
            };
            let error = std::io::Error::last_os_error();
            // SAFETY: `buffer` is aligned for the list and at least as long as it.
            let list = unsafe { &*buffer.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>() };
            if read != 0 {
                let count = (list.NumberOfProcessIdsInList as usize).min(room);
                let ids = &buffer[header..header + count];
                return Ok(ids.iter().map(|&id| id as u32).collect());
            }
            if error.raw_os_error() != Some(ERROR_MORE_DATA) {
                return Err(error);
            }
            room = (list.NumberOfAssignedProcesses as usize).max(room * 2);
        }
    }

    pub fn terminate(&self) -> TerminationResult {
        if unsafe { TerminateJobObject(self.0, 1) } != 0 {
            TerminationResult::terminated(TerminationMethod::JobObject)
        } else {
            let error = std::io::Error::last_os_error();
            TerminationResult::failed(TerminationMethod::JobObject, error.to_string())
        }
    }

    fn configure(&self, policy: &ResourcePolicy) -> Result<Vec<EnforcementEntry>, String> {
        let mut entries = Vec::new();
        {
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if let Some(memory) = policy.memory_bytes {
                limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
                limits.JobMemoryLimit = usize::try_from(memory)
                    .map_err(|_| "Windows Job memory limit exceeds platform size".to_string())?;
            }
            if let Some(processes) = policy.max_processes {
                limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
                limits.BasicLimitInformation.ActiveProcessLimit = processes;
            }
            let result = unsafe {
                SetInformationJobObject(
                    self.0,
                    JobObjectExtendedLimitInformation,
                    (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if result == 0 {
                return Err(format!(
                    "Could not configure Windows Job containment: {}",
                    std::io::Error::last_os_error()
                ));
            } else {
                if policy.memory_bytes.is_some() {
                    entries.push(enforced("memory", "windows-job-memory"));
                }
                if policy.max_processes.is_some() {
                    entries.push(enforced("processes", "windows-job-active-process"));
                }
            }
        }
        if let Some(cores) = policy.max_cpu_cores {
            let processors = std::thread::available_parallelism()
                .map(|value| value.get())
                .unwrap_or(1) as f64;
            let rate = ((cores / processors) * 10_000.0)
                .ceil()
                .clamp(1.0, 10_000.0) as u32;
            let cpu = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
                ControlFlags: JOB_OBJECT_CPU_RATE_CONTROL_ENABLE
                    | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
                Anonymous: windows_sys::Win32::System::JobObjects::JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0 {
                    CpuRate: rate,
                },
            };
            if unsafe {
                SetInformationJobObject(
                    self.0,
                    JobObjectCpuRateControlInformation,
                    (&cpu as *const JOBOBJECT_CPU_RATE_CONTROL_INFORMATION).cast(),
                    size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32,
                )
            } == 0
            {
                require_or_record(
                    policy.enforcement,
                    &mut entries,
                    true,
                    "cpu",
                    &std::io::Error::last_os_error().to_string(),
                )?;
            } else {
                entries.push(enforced("cpu", "windows-job-cpu-rate"));
            }
        }
        Ok(entries)
    }
}

fn enforced(resource: &str, method: &str) -> EnforcementEntry {
    EnforcementEntry {
        resource: resource.to_string(),
        status: "enforced".to_string(),
        method: method.to_string(),
        detail: None,
    }
}

fn require_or_record(
    mode: EnforcementMode,
    entries: &mut Vec<EnforcementEntry>,
    requested: bool,
    resource: &str,
    detail: &str,
) -> Result<(), String> {
    if !requested {
        return Ok(());
    }
    if mode == EnforcementMode::Required {
        return Err(format!(
            "Failed to enforce required Windows Job {resource} limit: {detail}"
        ));
    }
    entries.push(EnforcementEntry {
        resource: resource.to_string(),
        status: "unsupported".to_string(),
        method: "none".to_string(),
        detail: Some(detail.to_string()),
    });
    Ok(())
}

enum OpenedProcess {
    Found(OwnedHandle, String, bool),
    Missing,
    Unavailable(String),
}

pub fn identity(pid: u32) -> std::result::Result<String, String> {
    match open_process_with_identity(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
        OpenedProcess::Found(_, identity, _) => Ok(identity),
        OpenedProcess::Missing => Err(format!("Process {pid} exited before identity collection")),
        OpenedProcess::Unavailable(error) => Err(error),
    }
}

pub fn inspect(target: &ManagedTarget) -> InspectionResult {
    match open_process_with_identity(target.pid, PROCESS_QUERY_LIMITED_INFORMATION) {
        OpenedProcess::Missing => InspectionResult::exited(),
        OpenedProcess::Unavailable(error) => InspectionResult::unknown(error),
        OpenedProcess::Found(_, _, false) => InspectionResult::exited(),
        OpenedProcess::Found(_, identity, true) if identity != target.identity => {
            InspectionResult::mismatch()
        }
        OpenedProcess::Found(_, _, true) => InspectionResult::alive(),
    }
}

pub fn inspect_tcp_listeners(port: Option<u16>) -> Result<Vec<TcpListenerInfo>, String> {
    let sockets = get_sockets_info(
        AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6,
        ProtocolFlags::TCP,
    )
    .map_err(|error| error.to_string())?;
    let mut listeners = Vec::new();
    for socket in sockets {
        let ProtocolSocketInfo::Tcp(tcp) = socket.protocol_socket_info else {
            continue;
        };
        if tcp.state != TcpState::Listen || port.is_some_and(|expected| expected != tcp.local_port)
        {
            continue;
        }
        for pid in socket.associated_pids {
            let OpenedProcess::Found(_, identity, true) =
                open_process_with_identity(pid, PROCESS_QUERY_LIMITED_INFORMATION)
            else {
                continue;
            };
            listeners.push(TcpListenerInfo {
                protocol: if tcp.local_addr.is_ipv6() {
                    "tcp6"
                } else {
                    "tcp"
                },
                address: tcp.local_addr.to_string(),
                port: tcp.local_port,
                pid,
                process_group_id: None,
                identity,
                process_name: None,
            });
        }
    }
    Ok(listeners)
}

pub fn terminate(target: &ManagedTarget, _signal: &str) -> TerminationResult {
    let root = match open_process_with_identity(
        target.pid,
        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
    ) {
        OpenedProcess::Missing => {
            return TerminationResult::not_attempted(TerminationMethod::None, None);
        }
        OpenedProcess::Unavailable(error) => {
            return TerminationResult::not_attempted(TerminationMethod::None, Some(error));
        }
        OpenedProcess::Found(_, _, false) => {
            return TerminationResult::not_attempted(TerminationMethod::None, None);
        }
        OpenedProcess::Found(handle, identity, true) if identity == target.identity => handle,
        OpenedProcess::Found(_, _, true) => {
            return TerminationResult::not_attempted(
                TerminationMethod::None,
                Some("PID was reused by another process".to_string()),
            );
        }
    };

    let descendants = match open_descendants(target.pid) {
        Ok(handles) => handles,
        Err(error) => {
            return TerminationResult::failed(TerminationMethod::ProcessTree, error);
        }
    };

    let mut failures = Vec::new();
    if unsafe { TerminateProcess(root.0, 1) } == 0 {
        failures.push(std::io::Error::last_os_error().to_string());
    }
    for process in descendants.into_iter().rev() {
        if unsafe { TerminateProcess(process.0, 1) } == 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_ACCESS_DENIED) {
                failures.push(error.to_string());
            }
        }
    }
    if failures.is_empty() {
        TerminationResult::terminated(TerminationMethod::ProcessTree)
    } else {
        TerminationResult::failed(TerminationMethod::ProcessTree, failures.join("; "))
    }
}

pub fn initialize_command_pool(memory_bytes: u64) -> Result<(), String> {
    if COMMAND_POOL.get().is_none() {
        let _ = COMMAND_POOL.set(create_command_pool(memory_bytes)?);
    }
    Ok(())
}

/// Unlike the job of a command, it does not kill what it holds when it closes.
fn create_command_pool(memory_bytes: u64) -> Result<OwnedJob, String> {
    let job = create_job()?;
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_JOB_MEMORY;
    limits.JobMemoryLimit = usize::try_from(memory_bytes).unwrap_or(usize::MAX);
    let result = unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if result == 0 {
        return Err(format!(
            "Could not limit the memory of commands: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(job)
}

pub fn spawn_suspended_in_job(
    command: &mut Command,
    policy: &ResourcePolicy,
) -> std::result::Result<(Child, OwnedJob, Vec<EnforcementEntry>), String> {
    let pool = COMMAND_POOL.get().filter(|_| policy.low_priority);
    spawn_in_jobs(command, policy, pool)
}

fn spawn_in_jobs(
    command: &mut Command,
    policy: &ResourcePolicy,
    pool: Option<&OwnedJob>,
) -> std::result::Result<(Child, OwnedJob, Vec<EnforcementEntry>), String> {
    let job = create_job()?;
    let enforcement = job.configure(policy)?;
    let mut flags = CREATE_SUSPENDED | CREATE_NO_WINDOW;
    if policy.low_priority {
        // Child processes inherit this class.
        flags |= BELOW_NORMAL_PRIORITY_CLASS;
    }
    command.as_std_mut().creation_flags(flags);
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let process_handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA | PROCESS_TERMINATE,
            0,
            child.id().unwrap_or_default(),
        )
    };
    if process_handle.is_null() {
        let error = std::io::Error::last_os_error();
        let _ = child.start_kill();
        return Err(format!("Failed to open suspended process: {error}"));
    }
    let process_handle = OwnedHandle(process_handle);

    // The parent job comes first: a process can only move to a job nested in its own.
    if let Some(pool) = pool
        && unsafe { AssignProcessToJobObject(pool.0, process_handle.0) } == 0
    {
        let error = std::io::Error::last_os_error();
        let _ = child.start_kill();
        return Err(format!(
            "Failed to assign process to the command job: {error}"
        ));
    }
    if unsafe { AssignProcessToJobObject(job.0, process_handle.0) } == 0 {
        let error = std::io::Error::last_os_error();
        let _ = child.start_kill();
        return Err(format!("Failed to assign process to Windows Job: {error}"));
    }
    let pid = child.id().unwrap_or_default();
    if let Err(error) = resume_process_thread(pid) {
        let _ = job.terminate();
        let _ = child.start_kill();
        return Err(error);
    }
    Ok((child, job, enforcement))
}

fn open_process_with_identity(pid: u32, access: u32) -> OpenedProcess {
    let handle = unsafe { OpenProcess(access, 0, pid) };
    if handle.is_null() {
        let error = std::io::Error::last_os_error();
        return if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER) {
            OpenedProcess::Missing
        } else {
            OpenedProcess::Unavailable(error.to_string())
        };
    }
    let handle = OwnedHandle(handle);
    let identity = match creation_time(handle.0) {
        Ok(identity) => identity,
        Err(error) => return OpenedProcess::Unavailable(error),
    };
    let mut exit_code = 0;
    if unsafe { GetExitCodeProcess(handle.0, &mut exit_code) } == 0 {
        return OpenedProcess::Unavailable(std::io::Error::last_os_error().to_string());
    }
    OpenedProcess::Found(
        handle,
        format!("win32:{identity}"),
        exit_code == STILL_ACTIVE,
    )
}

fn creation_time(process: HANDLE) -> std::result::Result<String, String> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    if unsafe { GetProcessTimes(process, &mut creation, &mut exit, &mut kernel, &mut user) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let ticks = ((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64;
    Ok(ticks.to_string())
}

fn open_descendants(root_pid: u32) -> std::result::Result<Vec<OwnedHandle>, String> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let snapshot = OwnedHandle(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut parents = HashMap::new();
    let mut has_entry = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while has_entry {
        parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
        has_entry = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    let mut tree = HashSet::from([root_pid]);
    let mut changed = true;
    while changed {
        changed = false;
        for (&pid, &parent) in &parents {
            if tree.contains(&parent) && tree.insert(pid) {
                changed = true;
            }
        }
    }
    let mut handles = Vec::new();
    for pid in tree {
        if pid == root_pid {
            continue;
        }
        let handle = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
        if !handle.is_null() {
            handles.push(OwnedHandle(handle));
        }
    }
    Ok(handles)
}

fn create_job() -> Result<OwnedJob, String> {
    let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if handle.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(OwnedJob(handle))
}

fn resume_process_thread(pid: u32) -> Result<(), String> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let snapshot = OwnedHandle(snapshot);
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut has_entry = unsafe { Thread32First(snapshot.0, &mut entry) } != 0;
    while has_entry {
        if entry.th32OwnerProcessID == pid {
            let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            if !thread.is_null() {
                let thread = OwnedHandle(thread);
                if unsafe { ResumeThread(thread.0) } != u32::MAX {
                    return Ok(());
                }
            }
        }
        has_entry = unsafe { Thread32Next(snapshot.0, &mut entry) } != 0;
    }
    Err(format!("Unable to resume suspended process {pid}"))
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
