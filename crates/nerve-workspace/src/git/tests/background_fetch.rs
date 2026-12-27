use std::sync::Mutex;

use super::*;
use crate::ServiceError;

fn candidate(project: &str, repo: &str, group: &str, primary: bool) -> FetchCandidate {
    FetchCandidate {
        project_id: project.into(),
        repo: repo.into(),
        group: group.into(),
        primary,
    }
}

#[test]
fn cadence_backoff_and_first_delay_stay_in_bounds() {
    assert_eq!(interval(0.0), MIN_MS);
    assert!(interval(0.999_999) < MAX_MS);
    assert!(spread(7.0, MIN_MS) < MIN_MS);
    assert_eq!(backoff(1, 0.0), 2 * MIN_MS);
    assert_eq!(backoff(3, 0.0), 8 * MIN_MS);
    assert_eq!(backoff(30, 0.5), BACKOFF_CAP_MS);
}

#[test]
fn a_group_is_represented_by_its_primary_worktree() {
    let all = [
        candidate("p", "b", "g", false),
        candidate("q", "z", "g", true),
        candidate("p", "c", "h", false),
        candidate("p", "a", "h", false),
    ];
    let chosen = representatives(&all);
    assert_eq!(chosen["g"].repo, "z");
    assert_eq!(chosen["h"].repo, "a");
}

#[test]
fn new_groups_are_staggered_and_the_earliest_due_runs_first_after_the_gap() {
    let mut schedule = Schedule::default();
    let mut draws = [0.5, 0.25].into_iter();
    let mut random = move || draws.next().expect("one per new group");
    schedule.reconcile(&["a", "b"], 0, &mut random);
    assert_eq!(schedule.next(0), Next::WakeAt(MIN_MS / 4));
    assert_eq!(schedule.next(MIN_MS), Next::Fetch("b".into()));
    schedule.not_before = MIN_MS + 1;
    assert_eq!(schedule.next(MIN_MS), Next::WakeAt(MIN_MS + 1));
    schedule.reconcile(&["a"], MIN_MS, &mut random);
    assert_eq!(schedule.state("a").next_at, MIN_MS / 2);
    schedule.reconcile(&[], MIN_MS, &mut random);
    assert_eq!(schedule.next(MIN_MS), Next::Nothing);
}

#[derive(Default)]
struct Fake {
    started: Mutex<Vec<(u64, String)>>,
    since: Mutex<Option<Instant>>,
}

#[async_trait]
impl FetchBackend for Fake {
    async fn background_fetch(
        &self,
        _: CancellationToken,
        _: &str,
        repo: &str,
    ) -> Result<BackgroundFetch, Error> {
        let at = self.since.lock().expect("since").expect("started");
        let seconds = at.elapsed().as_secs();
        let mut started = self.started.lock().expect("started");
        started.push((seconds, repo.to_owned()));
        let attempts = started.iter().filter(|(_, r)| r == repo).count();
        match repo {
            "busy" if attempts == 1 => Ok(BackgroundFetch::Busy),
            "broken" => Err(ServiceError::internal("boom").into()),
            repo => Ok(BackgroundFetch::Done {
                moved: repo == "primary",
            }),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn each_visible_group_is_fetched_serially_with_retries_and_backoff() {
    let fake = Arc::new(Fake::default());
    *fake.since.lock().expect("since") = Some(Instant::now());
    let candidates = Arc::new(Mutex::new(vec![
        candidate("p", "linked", "g", false),
        candidate("p", "primary", "g", true),
        candidate("p", "busy", "h", true),
        candidate("p", "broken", "i", true),
    ]));
    let moved = Arc::new(Mutex::new(Vec::new()));
    let (visible, seen) = (candidates.clone(), moved.clone());
    let fetch = GitBackgroundFetch::start(
        fake.clone(),
        FetchHooks {
            candidates: Box::new(move || visible.lock().expect("candidates").clone()),
            moved: Box::new(move |members| {
                let repos: Vec<_> = members.into_iter().map(|m| m.repo).collect();
                seen.lock().expect("moved").push(repos);
            }),
            random: Box::new(|| 0.0),
        },
    );
    sleep(Duration::from_secs(60)).await;
    let started = fake.started.lock().expect("started").clone();
    assert_eq!(
        started,
        [
            (0, "primary".to_owned()),
            (5, "busy".to_owned()),
            (10, "broken".to_owned()),
            (35, "busy".to_owned()),
        ]
    );
    assert_eq!(*moved.lock().expect("moved"), [["linked", "primary"]]);
    sleep(Duration::from_secs(700)).await;
    let broken = fake
        .started
        .lock()
        .expect("started")
        .iter()
        .filter(|(_, repo)| repo == "broken")
        .count();
    assert_eq!(broken, 2, "retried after twice the interval");
    candidates.lock().expect("candidates").clear();
    sleep(Duration::from_secs(60)).await;
    let count = fake.started.lock().expect("started").len();
    sleep(Duration::from_secs(3_600)).await;
    assert_eq!(fake.started.lock().expect("started").len(), count);
    fetch.close().await;
}
