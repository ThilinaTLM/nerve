//! Recommended resource limits for the host. Port of `resource-policy.ts`.

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostFacts {
    pub logical_cpu_count: u64,
    pub effective_cpu_count: u64,
    pub total_memory_bytes: u64,
}

impl HostFacts {
    pub fn detect() -> Self {
        let mut logical = 1;
        let mut memory = 0;
        if let Ok(mut system) = sysinfo::System::new() {
            system.refresh_memory();
            system.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
            logical = system.cpus().len() as u64;
            memory = system.total_memory();
        }
        let effective = std::thread::available_parallelism().map_or(1, |count| count.get() as u64);
        Self {
            logical_cpu_count: logical.max(1),
            effective_cpu_count: effective.max(1),
            total_memory_bytes: memory.max(GIB),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recommendation {
    pub logical_cpu_count: u64,
    pub effective_cpu_count: u64,
    pub total_memory_mb: u64,
    pub max_concurrent_model_runs: u64,
    pub max_parallel_tools_per_run: u64,
    pub max_active_processes: u64,
    pub control_work_concurrency: u64,
}

pub fn recommend(facts: HostFacts) -> Recommendation {
    let logical = facts.logical_cpu_count.max(1);
    let cpu = facts.effective_cpu_count.max(1);
    let bytes = facts.total_memory_bytes.max(GIB);
    let gib = bytes as f64 / GIB as f64;
    let model_runs = if gib < 8.0 {
        4
    } else if gib < 12.0 {
        6
    } else {
        10
    };
    let usable = (gib - (gib * 0.25).max(4.0)).max(2.0);
    Recommendation {
        logical_cpu_count: logical,
        effective_cpu_count: cpu,
        total_memory_mb: (bytes / MIB).max(1),
        max_concurrent_model_runs: model_runs,
        max_parallel_tools_per_run: (1 + (cpu as f64).sqrt().floor() as u64).clamp(2, 4),
        max_active_processes: (cpu * 4).min((usable * 2.0).floor() as u64).clamp(8, 64),
        control_work_concurrency: cpu.clamp(2, 8),
    }
}
