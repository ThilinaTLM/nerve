#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Containment {
    JobObject,
    ProcessGroup,
    Other(String),
}

impl Containment {
    pub fn from_boundary(value: String) -> Self {
        match value.as_str() {
            "job-object" => Self::JobObject,
            "process-group" => Self::ProcessGroup,
            _ => Self::Other(value),
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::JobObject => "job-object",
            Self::ProcessGroup => "process-group",
            Self::Other(value) => value,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ManagedTarget {
    pub pid: u32,
    pub process_group_id: Option<u32>,
    pub containment: Containment,
    pub identity: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InspectionEvidence {
    AliveVerified,
    ExitedVerified,
    IdentityMismatch,
    Unknown,
}

impl InspectionEvidence {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AliveVerified => "alive_verified",
            Self::ExitedVerified => "exited_verified",
            Self::IdentityMismatch => "identity_mismatch",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InspectionResult {
    pub evidence: InspectionEvidence,
    pub detail: Option<String>,
}

impl InspectionResult {
    pub fn alive() -> Self {
        Self {
            evidence: InspectionEvidence::AliveVerified,
            detail: None,
        }
    }

    pub fn exited() -> Self {
        Self {
            evidence: InspectionEvidence::ExitedVerified,
            detail: None,
        }
    }

    pub fn mismatch() -> Self {
        Self {
            evidence: InspectionEvidence::IdentityMismatch,
            detail: Some("PID was reused by another process".to_string()),
        }
    }

    pub fn unknown(detail: impl Into<String>) -> Self {
        Self {
            evidence: InspectionEvidence::Unknown,
            detail: Some(detail.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminationMethod {
    #[cfg(windows)]
    JobObject,
    #[cfg(unix)]
    ProcessGroup,
    #[cfg(windows)]
    ProcessTree,
    #[cfg(unix)]
    DirectChild,
    None,
}

impl TerminationMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            #[cfg(windows)]
            Self::JobObject => "job-object",
            #[cfg(unix)]
            Self::ProcessGroup => "process-group",
            #[cfg(windows)]
            Self::ProcessTree => "process-tree",
            #[cfg(unix)]
            Self::DirectChild => "direct-child",
            Self::None => "none",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExitReason {
    Exited,
    Signal,
    Timeout,
    #[cfg(target_os = "linux")]
    MemoryLimit,
    #[cfg(target_os = "linux")]
    ProcessLimit,
    OutputLimit,
    Internal,
}

/// Model-visible: added to the output of a command that lost a process to the memory limit.
pub const MEMORY_LIMIT_NOTICE: &str = "[Nerve: the system killed a process of this command because all agent commands together reached their memory limit. Run it again with fewer parallel jobs, or after other commands have ended.]";

impl ExitReason {
    /// Whether the system killed a process of the tree to free memory. The command itself may
    /// have ended normally.
    pub fn is_memory_limit(self) -> bool {
        self.as_str() == "memory_limit"
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exited => "exited",
            Self::Signal => "signal",
            Self::Timeout => "timeout",
            #[cfg(target_os = "linux")]
            Self::MemoryLimit => "memory_limit",
            #[cfg(target_os = "linux")]
            Self::ProcessLimit => "process_limit",
            Self::OutputLimit => "output_limit",
            Self::Internal => "internal",
        }
    }
}

#[derive(Clone, Debug)]
pub struct EnforcementEntry {
    pub resource: String,
    pub status: String,
    pub method: String,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TerminationResult {
    pub attempted: bool,
    pub terminated: bool,
    pub method: TerminationMethod,
    pub error: Option<String>,
}

impl TerminationResult {
    pub fn not_attempted(method: TerminationMethod, error: Option<String>) -> Self {
        Self {
            attempted: false,
            terminated: false,
            method,
            error,
        }
    }

    pub fn terminated(method: TerminationMethod) -> Self {
        Self {
            attempted: true,
            terminated: true,
            method,
            error: None,
        }
    }

    pub fn failed(method: TerminationMethod, error: impl Into<String>) -> Self {
        Self {
            attempted: true,
            terminated: false,
            method,
            error: Some(error.into()),
        }
    }
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
