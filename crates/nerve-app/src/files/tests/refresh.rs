use super::*;

fn change(generation: u64, dirs: &[&str], full: bool) -> Change {
    Change {
        generation,
        directories: dirs.iter().map(|s| s.to_string()).collect(),
        full_refresh_required: full,
    }
}

fn dirs(names: &[&str]) -> RefreshScope {
    RefreshScope::Directories(names.iter().map(|s| s.to_string()).collect())
}

#[test]
fn ignores_stale_and_duplicate_generations() {
    let mut queue = RefreshQueue::default();
    queue.accept(change(2, &["a"], false));
    assert_eq!(queue.take(), Some(dirs(&["a"])));
    queue.finish();
    queue.accept(change(2, &["a"], false));
    assert_eq!(queue.take(), None);
    queue.accept(change(1, &["b"], false));
    assert_eq!(queue.take(), None);
    queue.accept(change(3, &["b"], false));
    assert_eq!(queue.take(), Some(dirs(&["b"])));
}

#[test]
fn merges_demands_that_arrive_during_a_refresh() {
    let mut queue = RefreshQueue::default();
    queue.accept(change(1, &["a"], false));
    assert_eq!(queue.take(), Some(dirs(&["a"])));
    queue.accept(change(2, &["b"], false));
    queue.accept(change(3, &["b", "c"], false));
    assert_eq!(queue.take(), None, "one at a time");
    queue.finish();
    assert_eq!(queue.take(), Some(dirs(&["b", "c"])));
}

#[test]
fn a_full_refresh_wins_the_merge() {
    let mut queue = RefreshQueue::default();
    queue.accept(change(1, &["a"], false));
    queue.accept(change(2, &[], true));
    assert_eq!(queue.take(), Some(RefreshScope::Full));
}

#[test]
fn a_manual_refresh_runs_even_for_a_seen_generation() {
    let mut queue = RefreshQueue::default();
    queue.accept(change(5, &["a"], false));
    queue.take();
    queue.finish();
    queue.request_full();
    assert_eq!(queue.take(), Some(RefreshScope::Full));
    queue.finish();
    queue.request_directories(vec!["x".into()]);
    assert_eq!(queue.take(), Some(dirs(&["x"])));
}
