use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use serde_json::Value;

use super::*;
use crate::activity::Activities;

struct Silent;

impl Notices for Silent {
    fn publish(&self, _kind: &str, _data: Value) {}
    fn publish_ephemeral(&self, _kind: &str, _data: Value) {}
}

struct Context {
    jobs: BackgroundJobs,
    activities: Activities,
    now: Arc<AtomicI64>,
}

fn setup() -> Context {
    let activities = Activities::new(Arc::new(Silent));
    let now = Arc::new(AtomicI64::new(1_000_000));
    let clock = now.clone();
    let jobs = BackgroundJobs::new(
        Arc::new(Silent),
        JobBell::new(activities.clone()),
        Some(Arc::new(move || clock.load(Ordering::SeqCst))),
    );
    Context {
        jobs,
        activities,
        now,
    }
}

fn job(
    id: &str,
    run: impl Fn(CancellationToken) -> BoxFuture<'static, JobResult> + Send + Sync + 'static,
) -> JobDefinition {
    JobDefinition {
        id: id.to_owned(),
        label: id.to_owned(),
        description: "d".to_owned(),
        interval: Duration::from_secs(300),
        timeout: Duration::from_secs(120),
        run: Arc::new(run),
    }
}

async fn settle(jobs: &BackgroundJobs) {
    let mut idle = jobs.lock().idle.subscribe();
    idle.wait_for(|idle| *idle).await.expect("pump");
}

fn view(jobs: &BackgroundJobs, at: usize) -> Value {
    serde_json::to_value(&jobs.list()[at]).expect("json")
}

#[tokio::test]
async fn failures_back_off_tell_the_user_and_clear_on_success() {
    let context = setup();
    let jobs = &context.jobs;
    let runs = Arc::new(AtomicUsize::new(0));
    let seen = runs.clone();
    jobs.register(job("sweep", move |_| {
        let run = seen.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            if run < 3 {
                Err("no network".to_owned())
            } else {
                Ok("Done.".to_owned())
            }
        })
    }))
    .expect("register");
    assert!(
        jobs.register(job("sweep", |_| Box::pin(async { Ok(String::new()) })))
            .is_err()
    );

    for (failures, delay) in [(1, 30_000), (2, 60_000), (3, 120_000)] {
        jobs.tick();
        settle(jobs).await;
        assert_eq!(runs.load(Ordering::SeqCst), failures);
        jobs.tick();
        assert_eq!(runs.load(Ordering::SeqCst), failures);
        context.now.fetch_add(delay, Ordering::SeqCst);
        assert_eq!(context.activities.list().len(), usize::from(failures == 3));
    }
    assert_eq!(view(jobs, 0)["status"], "failing");
    assert_eq!(context.activities.list()[0].title, "sweep keeps failing");
    jobs.tick();
    settle(jobs).await;
    assert!(context.activities.list().is_empty());
    let done = view(jobs, 0);
    assert_eq!(done["status"], "idle");
    assert_eq!(done["lastRun"]["outcome"]["summary"], "Done.");
    assert!(done["nextRun"].is_string());
}

#[tokio::test(start_paused = true)]
async fn runs_one_at_a_time_times_out_and_stops() {
    let context = setup();
    let jobs = &context.jobs;
    let slow = |token: CancellationToken| -> BoxFuture<'static, JobResult> {
        Box::pin(async move {
            token.cancelled().await;
            std::future::pending().await
        })
    };
    jobs.register(job("slow", slow)).expect("register");
    jobs.register(job("next", |_| Box::pin(async { Ok("ok".to_owned()) })))
        .expect("register");
    jobs.tick();
    tokio::task::yield_now().await;
    assert_eq!(view(jobs, 0)["status"], "running");
    assert_eq!(view(jobs, 1)["lastRun"], Value::Null);
    settle(jobs).await;
    assert_eq!(
        view(jobs, 0)["lastRun"]["outcome"]["error"],
        "Timed out after 2 min"
    );
    assert_eq!(view(jobs, 1)["lastRun"]["outcome"]["ok"], true);

    jobs.run_now("slow").expect("queued");
    tokio::task::yield_now().await;
    jobs.stop().await;
    assert!(jobs.run_now("slow").is_err());
}
