use super::*;

fn job(name: &str, phase: Phase, started: i64, ended: i64) -> Job {
    Job {
        id: 1,
        name: name.to_owned(),
        phase,
        created: started,
        started,
        ended,
    }
}

/// `slow` and `quick` side by side, then `package`, then `publish`.
fn reference() -> Vec<Job> {
    vec![
        job("slow", Phase::Passed, 0, 3600),
        job("quick", Phase::Passed, 0, 600),
        job("package", Phase::Passed, 3602, 3902),
        job("publish", Phase::Passed, 3905, 4025),
    ]
}

#[test]
fn time_left_follows_the_slowest_chain() {
    let jobs = [
        job("slow", Phase::Running, 10_000, 0),
        job("quick", Phase::Passed, 10_000, 10_600),
    ];
    // 2600 s of `slow`, then `package` and `publish`.
    assert_eq!(
        time_left(11_000, &jobs, &reference()),
        Some(2600 + 300 + 120)
    );
    // Later than last time: only the jobs behind it are left to count.
    assert_eq!(time_left(20_000, &jobs, &reference()), Some(300 + 120));
    assert_eq!(time_left(11_000, &jobs, &[]), None);
}

#[test]
fn prints_changes_and_a_summary_every_few_minutes() {
    let mut progress = Progress::new(10_000, reference());
    let mut jobs = vec![
        job("slow", Phase::Running, 10_000, 0),
        job("quick", Phase::Running, 10_000, 0),
    ];
    let first = progress.update(10_060, &jobs);
    assert!(
        first[0].contains("0 of 4 jobs passed, 2 running"),
        "{first:?}"
    );
    assert!(progress.update(10_100, &jobs).is_empty());

    jobs[1] = job("quick", Phase::Passed, 10_000, 10_120);
    assert_eq!(
        progress.update(10_130, &jobs),
        ["[    2m] passed   quick in 2m"]
    );

    let later = progress.update(10_400, &jobs);
    assert!(
        later[0].contains("1 of 4 jobs passed (+1), 1 running"),
        "{later:?}"
    );
    assert!(
        later[1].contains("slow for 6m (last time: 1h 00m)"),
        "{later:?}"
    );
}
