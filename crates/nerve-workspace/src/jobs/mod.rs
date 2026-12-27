//! Periodic daemon work. Jobs run one at a time on one wall-clock ticker, and their state
//! lives in memory: after a start or a sleep every overdue job runs once on the next tick.

mod notices;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::future::BoxFuture;
use nerve_compat::{date, number, utf16};
use nerve_contracts::BackgroundJob;
use serde_json::json;
use tokio::sync::watch;
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;

pub use notices::JobBell;

use crate::ServiceError;
use crate::ports::Notices;

const TICK: Duration = Duration::from_secs(30);
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);
const CHANGED_NOTICE: &str = "backgroundJobs.changed";

/// A short summary for Settings, or what went wrong. Neither may hold secrets.
pub type JobResult = Result<String, String>;
pub type JobRun = Arc<dyn Fn(CancellationToken) -> BoxFuture<'static, JobResult> + Send + Sync>;

/// A job is a sweep: each run does whatever its domain finds due.
#[derive(Clone)]
pub struct JobDefinition {
    /// Stable, e.g. `accounts.credential-refresh`.
    pub id: String,
    pub label: String,
    pub description: String,
    pub interval: Duration,
    /// Per run; the run is cancelled when it passes.
    pub timeout: Duration,
    pub run: JobRun,
}

/// The wall clock in epoch milliseconds.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

fn system_clock() -> Clock {
    Arc::new(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis() as i64)
    })
}

struct LastRun {
    started_at: i64,
    duration_ms: i64,
    outcome: JobResult,
}

struct Job {
    definition: JobDefinition,
    next_run_at: i64,
    failures: u32,
    queued: bool,
    running: Option<(i64, CancellationToken)>,
    last_run: Option<LastRun>,
}

struct State {
    jobs: Vec<Job>,
    queue: VecDeque<usize>,
    /// False while the pump task runs.
    idle: watch::Sender<bool>,
    ticker: Option<AbortHandle>,
    stopped: bool,
}

struct Inner {
    notices: Arc<dyn Notices>,
    bell: JobBell,
    clock: Clock,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct BackgroundJobs(Arc<Inner>);

fn iso(ms: i64) -> String {
    date::to_iso_string(ms).unwrap_or_default()
}

fn snapshot(job: &Job) -> Option<BackgroundJob> {
    let status = match (&job.running, job.failures) {
        (Some(_), _) => "running",
        (None, 0) => "idle",
        _ => "failing",
    };
    let definition = &job.definition;
    let mut value = json!({
        "id": definition.id,
        "label": definition.label,
        "description": definition.description,
        "intervalMs": definition.interval.as_millis() as u64,
        "status": status,
    });
    if let Some((started, _)) = &job.running {
        value["runningSince"] = json!(iso(*started));
    }
    if let Some(run) = &job.last_run {
        let outcome = match &run.outcome {
            Ok(summary) => json!({ "ok": true, "summary": summary }),
            Err(error) => json!({ "ok": false, "error": error }),
        };
        value["lastRun"] = json!({
            "startedAt": iso(run.started_at),
            "durationMs": run.duration_ms,
            "outcome": outcome,
        });
    }
    if job.running.is_none() && job.next_run_at != 0 {
        value["nextRun"] = json!(iso(job.next_run_at));
    }
    serde_json::from_value(value).ok()
}

/// Doubles from one tick up to the job's interval.
fn backoff(interval: Duration, failures: u32) -> Duration {
    interval.min(TICK.saturating_mul(1 << failures.saturating_sub(1).min(30)))
}

fn format_duration(duration: Duration) -> String {
    let ms = duration.as_millis() as u64;
    if ms.is_multiple_of(60_000) {
        format!("{} min", ms / 60_000)
    } else {
        format!(
            "{} s",
            number::to_js_string(number::math_round(ms as f64 / 1000.0))
        )
    }
}

impl BackgroundJobs {
    pub fn new(notices: Arc<dyn Notices>, bell: JobBell, clock: Option<Clock>) -> Self {
        Self(Arc::new(Inner {
            notices,
            bell,
            clock: clock.unwrap_or_else(system_clock),
            state: Mutex::new(State {
                jobs: Vec::new(),
                queue: VecDeque::new(),
                idle: watch::channel(true).0,
                ticker: None,
                stopped: false,
            }),
        }))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn publish(&self, job: &Job) {
        if let Some(job) = snapshot(job) {
            self.0
                .notices
                .publish(CHANGED_NOTICE, json!({ "job": job }));
        }
    }

    /// Registers before `start`; a job registered later is due on the next tick.
    pub fn register(&self, definition: JobDefinition) -> Result<(), ServiceError> {
        let mut state = self.lock();
        if state.stopped {
            return Err(ServiceError::internal("Background jobs are stopped."));
        }
        if state.jobs.iter().any(|j| j.definition.id == definition.id) {
            return Err(ServiceError::internal(format!(
                "Background job already registered: {}",
                definition.id
            )));
        }
        state.jobs.push(Job {
            definition,
            next_run_at: 0,
            failures: 0,
            queued: false,
            running: None,
            last_run: None,
        });
        Ok(())
    }

    /// Call once storage and migrations are ready. The first tick runs every job.
    pub fn start(&self) {
        {
            let mut state = self.lock();
            if state.ticker.is_some() || state.stopped {
                return;
            }
            let this = self.clone();
            let ticker = tokio::spawn(async move {
                let mut ticks = tokio::time::interval(TICK);
                loop {
                    ticks.tick().await;
                    this.tick();
                }
            });
            state.ticker = Some(ticker.abort_handle());
        }
        self.tick();
    }

    pub fn list(&self) -> Vec<BackgroundJob> {
        self.lock().jobs.iter().filter_map(snapshot).collect()
    }

    /// Queues a run now unless the job is already running or queued.
    pub fn run_now(&self, id: &str) -> Result<BackgroundJob, ServiceError> {
        let mut state = self.lock();
        let Some(index) = state.jobs.iter().position(|j| j.definition.id == id) else {
            return Err(ServiceError::internal(format!(
                "Unknown background job: {id}"
            )));
        };
        if state.stopped {
            return Err(ServiceError::internal("Background jobs are stopped."));
        }
        let job = &state.jobs[index];
        if job.running.is_none() && !job.queued {
            self.enqueue(&mut state, index, true);
        }
        snapshot(&state.jobs[index]).ok_or_else(|| ServiceError::internal("Invalid background job"))
    }

    /// Queues every job whose time has passed.
    pub fn tick(&self) {
        let mut state = self.lock();
        if state.stopped {
            return;
        }
        let now = (self.0.clock)();
        for index in 0..state.jobs.len() {
            let job = &state.jobs[index];
            if job.running.is_none() && !job.queued && job.next_run_at <= now {
                self.enqueue(&mut state, index, false);
            }
        }
    }

    fn enqueue(&self, state: &mut State, index: usize, first: bool) {
        state.jobs[index].queued = true;
        if first {
            state.queue.push_front(index);
        } else {
            state.queue.push_back(index);
        }
        self.publish(&state.jobs[index]);
        if state.idle.send_replace(false) {
            let this = self.clone();
            tokio::spawn(async move { this.pump().await });
        }
    }

    async fn pump(&self) {
        loop {
            let next = {
                let mut state = self.lock();
                let next = state.queue.pop_front().filter(|_| !state.stopped);
                if next.is_none() {
                    state.idle.send_replace(true);
                }
                next
            };
            let Some(index) = next else {
                return;
            };
            self.run(index).await;
        }
    }

    async fn run(&self, index: usize) {
        let cancel = CancellationToken::new();
        let started = (self.0.clock)();
        let definition = {
            let mut state = self.lock();
            let job = &mut state.jobs[index];
            job.queued = false;
            job.running = Some((started, cancel.clone()));
            self.publish(job);
            job.definition.clone()
        };
        // In its own task: a run that ignores its timeout is left behind, not waited for.
        let run = definition.run.clone();
        let token = cancel.clone();
        let task = tokio::spawn(async move { run(token).await });
        let outcome = match tokio::time::timeout(definition.timeout, task).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(error)) => Err(error.to_string()),
            Err(_) => {
                cancel.cancel();
                Err(format!(
                    "Timed out after {}",
                    format_duration(definition.timeout)
                ))
            }
        };
        let outcome = outcome.map_err(|error| utf16::truncate(&error, 500).to_owned());
        let finished = (self.0.clock)();
        let failures = {
            let mut state = self.lock();
            let job = &mut state.jobs[index];
            job.running = None;
            job.failures = match outcome {
                Ok(_) => 0,
                Err(_) => job.failures + 1,
            };
            let delay = match outcome {
                Ok(_) => definition.interval,
                Err(_) => backoff(definition.interval, job.failures),
            };
            job.next_run_at = finished.saturating_add(delay.as_millis() as i64);
            job.last_run = Some(LastRun {
                started_at: started,
                duration_ms: (finished - started).max(0),
                outcome: outcome.clone(),
            });
            if let Err(error) = &outcome {
                tracing::warn!("Background job {} failed: {error}", definition.id);
            }
            self.publish(job);
            job.failures
        };
        self.0
            .bell
            .outcome(&definition, failures, outcome.err().as_deref());
    }

    /// No new runs start; running ones are cancelled and awaited for a bounded time.
    pub async fn stop(&self) {
        let mut idle = {
            let mut state = self.lock();
            state.stopped = true;
            if let Some(ticker) = state.ticker.take() {
                ticker.abort();
            }
            state.queue.clear();
            for job in &mut state.jobs {
                job.queued = false;
                if let Some((_, cancel)) = &job.running {
                    cancel.cancel();
                }
            }
            state.idle.subscribe()
        };
        let _ = tokio::time::timeout(SHUTDOWN_GRACE, idle.wait_for(|idle| *idle)).await;
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
