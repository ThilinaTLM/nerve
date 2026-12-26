//! Opt-in performance diagnostics: content free counters and one sample of the
//! process every ten seconds, in `logs/performance-<session>.jsonl`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use nerve_contracts::OPERATIONS;
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

const SAMPLE_INTERVAL: Duration = Duration::from_secs(10);
/// How often the runtime's scheduling delay is measured.
const PROBE: Duration = Duration::from_millis(20);

#[derive(Default, Clone, Copy)]
struct Aggregate {
    count: f64,
    total_duration_ms: Option<f64>,
    max_duration_ms: f64,
}

impl Aggregate {
    fn observe(&mut self, duration: f64) {
        self.count += 1.0;
        *self.total_duration_ms.get_or_insert(0.0) += duration;
        self.max_duration_ms = self.max_duration_ms.max(duration);
    }

    fn wire(self) -> Value {
        let mut value = json!({ "count": self.count });
        if let Some(total) = self.total_duration_ms {
            value["totalDurationMs"] = total.into();
            value["maxDurationMs"] = self.max_duration_ms.into();
        }
        value
    }
}

#[derive(Default)]
struct Totals {
    metrics: HashMap<String, Aggregate>,
    operations: HashMap<String, Aggregate>,
    gauges: HashMap<&'static str, f64>,
}

/// Does nothing until enabled.
#[derive(Default)]
pub struct Collector {
    enabled: AtomicBool,
    totals: Mutex<Totals>,
}

/// The collector of this process.
pub static COLLECTOR: LazyLock<Collector> = LazyLock::new(Collector::default);

/// Operations are counted by name only for known methods.
fn known(operation: &str) -> bool {
    OPERATIONS.iter().any(|spec| spec.method == operation)
}

impl Collector {
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    pub fn enable(&self) {
        self.enabled.store(true, Ordering::Release);
    }

    fn totals(&self) -> MutexGuard<'_, Totals> {
        self.totals.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn record(&self, metric: &str, operation: Option<&str>, apply: impl Fn(&mut Aggregate)) {
        if !self.enabled() {
            return;
        }
        let mut totals = self.totals();
        apply(totals.metrics.entry(metric.to_owned()).or_default());
        if let Some(operation) = operation.filter(|operation| known(operation)) {
            let key = format!("{metric}:{operation}");
            apply(totals.operations.entry(key).or_default());
        }
    }

    pub fn count(&self, metric: &str, amount: f64, operation: Option<&str>) {
        if amount.is_finite() && amount >= 0.0 {
            self.record(metric, operation, |aggregate| aggregate.count += amount);
        }
    }

    pub fn duration(&self, metric: &str, milliseconds: f64, operation: Option<&str>) {
        if milliseconds.is_finite() && milliseconds >= 0.0 {
            self.record(metric, operation, |aggregate| {
                aggregate.observe(milliseconds)
            });
        }
    }

    pub fn gauge(&self, name: &'static str, value: f64) {
        if self.enabled() && value.is_finite() && value >= 0.0 {
            self.totals().gauges.insert(name, value);
        }
    }

    /// Counters start over with each sample; gauges stay.
    pub fn snapshot_and_reset(&self) -> Value {
        let mut totals = self.totals();
        let entries = |map: &mut HashMap<String, Aggregate>| {
            std::mem::take(map)
                .into_iter()
                .map(|(name, aggregate)| (name, aggregate.wire()))
                .collect::<Map<String, Value>>()
        };
        let metrics = entries(&mut totals.metrics);
        let operations = entries(&mut totals.operations);
        let gauges: Map<String, Value> = totals
            .gauges
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).into()))
            .collect();
        json!({ "metrics": metrics, "operations": operations, "gauges": gauges })
    }
}

/// The counters `nerve-workspace` services report to.
pub struct WorkspaceCounters;

impl nerve_workspace::ports::Counters for WorkspaceCounters {
    fn count(&self, name: &str, amount: u64) {
        COLLECTOR.count(name, amount as f64, None);
    }

    fn duration(&self, name: &str, milliseconds: f64) {
        COLLECTOR.duration(name, milliseconds, None);
    }
}

/// How many projects, conversations and launches there are.
#[async_trait]
pub trait Counts: Send + Sync {
    async fn counts(&self) -> Value;
}

fn session_file(session: Option<&str>, now_iso: &str, pid: u32) -> String {
    let safe = session.filter(|id| {
        id.len() <= 128
            && id.starts_with(|c: char| c.is_ascii_alphanumeric())
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    });
    let session = safe.map(str::to_owned).unwrap_or_else(|| {
        let stamp = now_iso.replace(['-', ':', '.'], "");
        format!("{stamp}-daemon-{pid}")
    });
    format!("performance-{session}.jsonl")
}

fn cpu_time() -> Duration {
    #[cfg(unix)]
    // SAFETY: `getrusage` only fills the struct given to it.
    unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(libc::RUSAGE_SELF, &mut usage) == 0 {
            let time = |value: libc::timeval| {
                Duration::new(value.tv_sec as u64, value.tv_usec as u32 * 1000)
            };
            return time(usage.ru_utime) + time(usage.ru_stime);
        }
    }
    Duration::ZERO
}

fn resident_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
        let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
        // SAFETY: `sysconf` has no preconditions.
        let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        Some(pages * u64::try_from(size).ok()?)
    }
    #[cfg(not(target_os = "linux"))]
    None
}

/// Nearest-rank percentile of sorted delays.
fn percentile(sorted: &[f64], percent: f64) -> Option<f64> {
    let rank = (sorted.len() as f64 * percent / 100.0).ceil() as usize;
    sorted.get(rank.saturating_sub(1)).copied()
}

/// Collects the runtime's scheduling delay, its counterpart of event-loop delay.
async fn probe_delays(delays: Arc<Mutex<Vec<f64>>>, stop: CancellationToken) {
    loop {
        let asked = Instant::now();
        tokio::select! {
            () = stop.cancelled() => return,
            () = tokio::time::sleep(PROBE) => {}
        }
        let late = asked.elapsed().saturating_sub(PROBE);
        let mut delays = delays.lock().unwrap_or_else(|e| e.into_inner());
        delays.push(late.as_secs_f64() * 1000.0);
    }
}

/// Enables the collector and writes a sample at once and every ten seconds,
/// until `stop`. A sample is skipped while the one before is being written.
pub fn start(home: &Path, counts: Arc<dyn Counts>, stop: CancellationToken) {
    COLLECTOR.enable();
    let pid = std::process::id();
    let now = nerve_compat::date::to_iso_string(crate::access::clock::system()());
    let session = std::env::var("NERVE_PERFORMANCE_SESSION_ID").ok();
    let file = session_file(session.as_deref(), &now.unwrap_or_default(), pid);
    let path: PathBuf = home.join("logs").join(file);
    let delays: Arc<Mutex<Vec<f64>>> = Arc::default();
    tokio::spawn(probe_delays(delays.clone(), stop.clone()));
    tokio::spawn(async move {
        let started = *crate::diagnostics::crash::PROCESS_START;
        let (mut cpu, mut at) = (cpu_time(), Instant::now());
        let mut ticks = tokio::time::interval(SAMPLE_INTERVAL);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut warned = false;
        loop {
            tokio::select! {
                () = stop.cancelled() => return,
                _ = ticks.tick() => {}
            }
            let (now_cpu, now) = (cpu_time(), Instant::now());
            let window = now.duration_since(at);
            let used = now_cpu.saturating_sub(cpu);
            (cpu, at) = (now_cpu, now);
            let mut late = std::mem::take(&mut *delays.lock().unwrap_or_else(|e| e.into_inner()));
            late.sort_by(f64::total_cmp);
            let time = nerve_compat::date::to_iso_string(crate::access::clock::system()());
            let mut record = json!({
                "type": "nerve.performance",
                "source": "daemon",
                "ts": time.unwrap_or_default(),
                "pid": pid,
                "uptimeMs": started.elapsed().as_millis() as u64,
                "sampleWindowMs": window.as_secs_f64() * 1000.0,
                "eventLoopDelayMs": {
                    "medianMs": percentile(&late, 50.0),
                    "p95Ms": percentile(&late, 95.0),
                    "maxMs": late.last(),
                },
                "rssBytes": resident_bytes(),
                "counts": counts.counts().await,
                "activity": COLLECTOR.snapshot_and_reset(),
            });
            if window > Duration::ZERO {
                record["cpuPercent"] = (used.as_secs_f64() / window.as_secs_f64() * 100.0).into();
            }
            let written =
                nerve_storage::files::append_json_lines(&path, &[record], Some(0o600)).await;
            if let Err(error) = written
                && !warned
            {
                warned = true;
                tracing::warn!(%error, "performance sampling failed");
            }
        }
    });
}

#[cfg(test)]
#[path = "tests/performance.rs"]
mod tests;
