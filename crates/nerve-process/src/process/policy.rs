const DEFAULT_QUEUE_BYTES: u64 = 1024 * 1024;
const DEFAULT_BATCH_BYTES: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnforcementMode {
    Required,
    BestEffort,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputOverflow {
    Truncate,
    Terminate,
}

#[derive(Clone, Debug, Default)]
pub struct RequestedPolicy {
    pub enforcement: Option<String>,
    /// The tree gets CPU time after everything at normal priority; idle CPU is still used
    /// in full. Best effort: it never fails a spawn.
    pub low_priority: bool,
    pub memory_bytes: Option<f64>,
    pub max_cpu_cores: Option<f64>,
    pub max_processes: Option<f64>,
    pub wall_time_ms: Option<f64>,
    pub output: Option<RequestedOutputPolicy>,
}

#[derive(Clone, Debug, Default)]
pub struct RequestedOutputPolicy {
    pub queue_bytes: Option<f64>,
    pub batch_bytes: Option<f64>,
    pub total_bytes: Option<f64>,
    pub overflow: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ResourcePolicy {
    pub enforcement: EnforcementMode,
    pub low_priority: bool,
    pub memory_bytes: Option<u64>,
    pub max_cpu_cores: Option<f64>,
    pub max_processes: Option<u32>,
    pub wall_time_ms: Option<u64>,
    pub output: OutputPolicy,
}

#[derive(Clone, Debug)]
pub struct OutputPolicy {
    pub queue_bytes: usize,
    pub batch_bytes: usize,
    pub total_bytes: Option<u64>,
    pub overflow: Option<OutputOverflow>,
}

impl ResourcePolicy {
    pub fn normalize(requested: RequestedPolicy) -> Result<Self, String> {
        let enforcement = match requested.enforcement.as_deref().unwrap_or("best-effort") {
            "required" => EnforcementMode::Required,
            "best-effort" => EnforcementMode::BestEffort,
            value => return Err(format!("Unknown managed-process enforcement mode: {value}")),
        };
        let output = requested.output.unwrap_or_default();
        let queue_bytes = positive_integer(
            "policy.output.queueBytes",
            output.queue_bytes.unwrap_or(DEFAULT_QUEUE_BYTES as f64),
        )?;
        let batch_bytes = positive_integer(
            "policy.output.batchBytes",
            output.batch_bytes.unwrap_or(DEFAULT_BATCH_BYTES as f64),
        )?;
        if batch_bytes > queue_bytes {
            return Err("policy.output.batchBytes must not exceed queueBytes".to_string());
        }
        let total_bytes =
            optional_positive_integer("policy.output.totalBytes", output.total_bytes)?;
        let overflow = match output.overflow.as_deref() {
            Some("truncate") => Some(OutputOverflow::Truncate),
            Some("terminate") => Some(OutputOverflow::Terminate),
            Some(value) => {
                return Err(format!(
                    "Unknown managed-process output overflow mode: {value}"
                ));
            }
            None => None,
        };
        if total_bytes.is_some() && overflow.is_none() {
            return Err("policy.output.overflow is required when totalBytes is set".to_string());
        }
        if total_bytes.is_none() && overflow.is_some() {
            return Err("policy.output.totalBytes is required when overflow is set".to_string());
        }
        let max_cpu_cores = match requested.max_cpu_cores {
            Some(value) if value.is_finite() && value > 0.0 => Some(value),
            Some(_) => {
                return Err("policy.maxCpuCores must be a finite positive number".to_string());
            }
            None => None,
        };
        Ok(Self {
            enforcement,
            low_priority: requested.low_priority,
            memory_bytes: optional_positive_integer("policy.memoryBytes", requested.memory_bytes)?,
            max_cpu_cores,
            max_processes: optional_positive_integer(
                "policy.maxProcesses",
                requested.max_processes,
            )?
            .map(|value| {
                u32::try_from(value).map_err(|_| "policy.maxProcesses exceeds u32".to_string())
            })
            .transpose()?,
            wall_time_ms: optional_positive_integer("policy.wallTimeMs", requested.wall_time_ms)?,
            output: OutputPolicy {
                queue_bytes: usize::try_from(queue_bytes)
                    .map_err(|_| "policy.output.queueBytes exceeds platform size".to_string())?,
                batch_bytes: usize::try_from(batch_bytes)
                    .map_err(|_| "policy.output.batchBytes exceeds platform size".to_string())?,
                total_bytes,
                overflow,
            },
        })
    }
}

fn optional_positive_integer(name: &str, value: Option<f64>) -> Result<Option<u64>, String> {
    value.map(|value| positive_integer(name, value)).transpose()
}

fn positive_integer(name: &str, value: f64) -> Result<u64, String> {
    if !value.is_finite() || value <= 0.0 || value.fract() != 0.0 || value > 9_007_199_254_740_991.0
    {
        return Err(format!("{name} must be a positive safe integer"));
    }
    Ok(value as u64)
}

#[cfg(test)]
#[path = "tests/policy.rs"]
mod tests;
