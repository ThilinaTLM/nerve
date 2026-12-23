use super::*;

fn entry(path: &str, kind: EntryKind) -> Entry {
    Entry {
        path: path.into(),
        name: path.rsplit('/').next().unwrap().into(),
        kind,
        symlink: false,
        ignored: None,
    }
}

fn page(paths: &[&str], next: Option<&str>) -> Loaded {
    Loaded {
        entries: paths.iter().map(|p| entry(p, EntryKind::File)).collect(),
        next_cursor: next.map(String::from),
        pages: 1,
    }
}

fn paths(d: &Directory) -> Vec<&str> {
    d.entries.iter().map(|e| e.path.as_str()).collect()
}

#[test]
fn one_load_at_a_time_and_no_append_without_a_cursor() {
    let mut dir = Directory::new("a");
    assert!(dir.begin(LoadKind::Append).is_none());
    let request = dir.begin(LoadKind::First).unwrap();
    assert!(dir.begin(LoadKind::Refresh).is_none());
    assert!(dir.finish(&request, page(&["a/x"], None)));
    assert!(!dir.is_busy());
}

#[test]
fn pages_append_merge_by_path_and_keep_the_cursor() {
    let mut dir = Directory::new("");
    let first = dir.begin(LoadKind::First).unwrap();
    dir.finish(&first, page(&["a", "b"], Some("c1")));
    assert!(dir.can_append());
    let next = dir.begin(LoadKind::Append).unwrap();
    assert_eq!(next.cursor.as_deref(), Some("c1"));
    dir.finish(&next, page(&["b", "c"], None));
    assert_eq!(paths(&dir), ["a", "b", "c"]);
    assert_eq!(dir.pages_loaded, 2);
    assert!(dir.next_cursor.is_none());
}

#[test]
fn a_refresh_reloads_the_pages_it_held_and_keeps_the_listing_until_then() {
    let mut dir = Directory::new("");
    let first = dir.begin(LoadKind::First).unwrap();
    dir.finish(&first, page(&["a"], Some("c1")));
    let more = dir.begin(LoadKind::Append).unwrap();
    dir.finish(&more, page(&["b"], None));
    let refresh = dir.begin(LoadKind::Refresh).unwrap();
    assert_eq!(refresh.pages, 2);
    assert!(dir.refreshing);
    assert_eq!(paths(&dir), ["a", "b"]);
    dir.finish(
        &refresh,
        Loaded {
            entries: vec![entry("z", EntryKind::File)],
            next_cursor: None,
            pages: 2,
        },
    );
    assert_eq!(paths(&dir), ["z"]);
}

#[test]
fn a_failure_keeps_the_listing_and_a_retry_clears_it() {
    let mut dir = Directory::new("");
    let first = dir.begin(LoadKind::First).unwrap();
    dir.finish(&first, page(&["a"], None));
    let refresh = dir.begin(LoadKind::Refresh).unwrap();
    dir.fail(&refresh, "boom".into());
    assert_eq!(dir.error.as_deref(), Some("boom"));
    assert_eq!(paths(&dir), ["a"]);
    assert!(!dir.can_append());
    dir.begin(LoadKind::Refresh).unwrap();
    assert!(dir.error.is_none());
}

#[test]
fn a_superseded_result_is_dropped() {
    let mut dir = Directory::new("");
    let old = dir.begin(LoadKind::First).unwrap();
    // Something reset the load (a newer begin after the flags cleared).
    dir.loading = false;
    let new = dir.begin(LoadKind::First).unwrap();
    assert!(!dir.finish(&old, page(&["old"], None)));
    assert!(dir.finish(&new, page(&["new"], None)));
    assert_eq!(paths(&dir), ["new"]);
}

fn loaded_cache() -> ProjectCache {
    let mut cache = ProjectCache::default();
    for dir in ["", "a", "a/b", "c"] {
        let d = cache.directory_mut(dir);
        let request = d.begin(LoadKind::First).unwrap();
        let entries = match dir {
            "" => vec![
                entry("a", EntryKind::Directory),
                entry("c", EntryKind::Directory),
            ],
            "a" => vec![entry("a/b", EntryKind::Directory)],
            _ => vec![],
        };
        d.finish(
            &request,
            Loaded {
                entries,
                next_cursor: None,
                pages: 1,
            },
        );
    }
    cache.expand("a");
    cache.expand("a/b");
    cache.expand("c");
    cache
}

#[test]
fn expanding_loads_once_and_reloads_stale_folders() {
    let mut cache = ProjectCache::default();
    let (path, request) = cache.expand("a").unwrap();
    assert_eq!((path.as_str(), request.kind), ("a", LoadKind::First));
    // Loading: a second expand has nothing to start.
    assert!(cache.expand("a").is_none());
    cache.directory_mut("a").finish(&request, page(&[], None));
    assert!(cache.expand("a").is_none());

    cache.collapse("a");
    assert!(!cache.is_expanded("a"));
    let (_, request) = cache.expand("a").unwrap();
    assert_eq!(request.kind, LoadKind::Refresh);
}

#[test]
fn collapsing_marks_the_folder_and_what_is_under_it_stale() {
    let mut cache = loaded_cache();
    cache.collapse("a");
    assert!(cache.directory("a").unwrap().stale);
    assert!(cache.directory("a/b").unwrap().stale);
    assert!(!cache.directory("c").unwrap().stale);
    assert!(!cache.directory("").unwrap().stale);
    cache.collapse_all();
    assert!(cache.directory("c").unwrap().stale);
    assert!(!cache.directory("").unwrap().stale);
    assert_eq!(cache.monitored_directories(), [""]);
}

#[test]
fn symlinked_folders_do_not_expand() {
    let mut cache = loaded_cache();
    let mut link = entry("link", EntryKind::Directory);
    link.symlink = true;
    cache.directory_mut("").entries.push(link);
    assert!(cache.expand("link").is_none());
    assert!(!cache.is_expanded("link"));
}

#[test]
fn monitored_directories_are_the_root_and_the_expanded_in_order() {
    let cache = loaded_cache();
    assert_eq!(cache.monitored_directories(), ["", "a", "a/b", "c"]);
}

#[test]
fn refresh_targets_are_watched_cached_folders() {
    let mut cache = loaded_cache();
    let want = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(cache.refresh_targets(None), ["", "a", "a/b", "c"]);
    assert_eq!(
        cache.refresh_targets(Some(&want(&["c", "zzz", "c", "d"]))),
        ["c"]
    );
    cache.collapse("c");
    assert_eq!(
        cache.refresh_targets(Some(&want(&["c"]))),
        Vec::<String>::new()
    );
    cache.mark_unmonitored_stale(&want(&["c"]));
    assert!(cache.directory("c").unwrap().stale);
}

#[test]
fn discard_and_retarget_follow_deletes_and_moves() {
    let mut cache = loaded_cache();
    cache.retarget("a", "x");
    assert!(cache.directory("a").is_none() && cache.directory("a/b").is_none());
    assert_eq!(cache.monitored_directories(), ["", "x", "x/b", "c"]);

    cache.discard("c");
    assert!(cache.directory("c").is_none());
    assert!(!cache.is_expanded("c"));
    assert!(cache.directory("").is_some());
}

#[test]
fn finds_entries_through_their_parent_listing() {
    let cache = loaded_cache();
    assert!(cache.entry("a/b").unwrap().is_dir());
    assert!(cache.entry("nope").is_none());
}
