use super::*;

fn dirs(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

#[test]
fn under_the_cap_keeps_everything_once() {
    let limited = limit_monitored_directories(&dirs(&["", "a", "a", "b"]), 512);
    assert_eq!(limited.directories, dirs(&["", "a", "b"]));
    assert_eq!(limited.requested, 3);
}

#[test]
fn over_the_cap_keeps_the_root_and_the_newest() {
    let input = dirs(&["", "a", "b", "c", "d"]);
    let limited = limit_monitored_directories(&input, 3);
    assert_eq!(limited.directories, dirs(&["", "c", "d"]));
    assert_eq!(limited.requested, 5);
}

#[test]
fn describes_each_monitor_problem() {
    assert!(
        describe_monitor_state(false, false, 1, 1)
            .unwrap()
            .contains("off")
    );
    assert!(
        describe_monitor_state(true, true, 1, 1)
            .unwrap()
            .contains("degraded")
    );
    assert!(
        describe_monitor_state(true, false, 5, 3)
            .unwrap()
            .contains("3 of 5")
    );
    assert_eq!(describe_monitor_state(true, false, 3, 3), None);
}

#[test]
fn the_queue_sends_one_request_at_a_time_and_keeps_the_latest_demand() {
    let sync = |dirs: &[&str]| MonitorJob::Sync {
        project_id: "p".into(),
        directories: super::tests::dirs(dirs),
    };
    let mut queue = MonitorQueue::default();
    queue.demand(sync(&[""]));
    assert_eq!(queue.take(), Some(sync(&[""])));
    // Busy: later demands wait, and replace each other.
    queue.demand(sync(&["", "a"]));
    queue.demand(sync(&["", "a", "b"]));
    assert_eq!(queue.take(), None);
    assert!(queue.has_pending("p"));
    queue.finish();
    assert_eq!(queue.take(), Some(sync(&["", "a", "b"])));
    queue.finish();
    assert_eq!(queue.take(), None);
}

#[test]
fn a_clear_follows_the_previous_project_in_order() {
    let mut queue = MonitorQueue::default();
    queue.demand(MonitorJob::Clear {
        project_id: "old".into(),
    });
    queue.demand(MonitorJob::Sync {
        project_id: "new".into(),
        directories: dirs(&[""]),
    });
    assert!(matches!(queue.take(), Some(MonitorJob::Clear { .. })));
    queue.finish();
    assert!(matches!(queue.take(), Some(MonitorJob::Sync { .. })));
}
