use std::collections::HashMap;

use super::*;
use crate::files::cache::EntryKind;

fn entry(path: &str, kind: EntryKind) -> Entry {
    Entry {
        path: path.into(),
        name: path.rsplit('/').next().unwrap().into(),
        kind,
        symlink: false,
        ignored: None,
    }
}

fn project() -> HashMap<String, Vec<Entry>> {
    let mut m = HashMap::new();
    m.insert(
        String::new(),
        vec![
            entry(".git", EntryKind::Directory),
            entry("src", EntryKind::Directory),
            entry("docs", EntryKind::Directory),
            entry("README.md", EntryKind::File),
        ],
    );
    m.insert(
        "src".into(),
        vec![
            entry("src/main.rs", EntryKind::File),
            entry("src/ui", EntryKind::Directory),
        ],
    );
    m.insert(
        "src/ui".into(),
        vec![entry("src/ui/Panel.rs", EntryKind::File)],
    );
    m
}

fn options(filter: &str) -> ViewOptions {
    ViewOptions {
        filter: filter.into(),
        ..Default::default()
    }
}

#[test]
fn no_filter_shows_everything() {
    let m = project();
    let v = compute_visible(&options(""), &|d| m.get(d).map(Vec::as_slice));
    assert!(v.allows("anything"));
}

#[test]
fn a_filter_keeps_matches_and_the_folders_leading_to_them() {
    let m = project();
    let v = compute_visible(&options("PANEL"), &|d| m.get(d).map(Vec::as_slice));
    assert!(v.allows("src/ui/Panel.rs"));
    assert!(v.allows("src/ui") && v.allows("src"));
    assert!(!v.allows("src/main.rs") && !v.allows("README.md"));
    assert!(v.forced_open.contains("src") && v.forced_open.contains("src/ui"));
}

#[test]
fn a_matching_folder_shows_without_opening() {
    let m = project();
    let v = compute_visible(&options("docs"), &|d| m.get(d).map(Vec::as_slice));
    assert!(v.allows("docs"));
    assert!(!v.forced_open.contains("docs"));
}

#[test]
fn hidden_folders_hide_their_matches() {
    let m = project();
    let mut o = options("main");
    o.hide_dotfiles = true;
    // Only `src` is in the way here; hiding `.git` does not matter.
    let v = compute_visible(&o, &|d| m.get(d).map(Vec::as_slice));
    assert!(v.allows("src/main.rs"));
    let mut o = options("main");
    o.hide_ignored = true;
    let mut hidden = project();
    hidden.get_mut("").unwrap()[1].ignored = Some(true);
    let v = compute_visible(&o, &|d| hidden.get(d).map(Vec::as_slice));
    assert!(!v.allows("src/main.rs"));
}

#[test]
fn preferences_hide_dotfiles_and_ignored_entries() {
    let m = project();
    let mut ignored = entry("target", EntryKind::Directory);
    ignored.ignored = Some(true);
    let mut entries = m[""].clone();
    entries.push(ignored);
    let names = |o: &ViewOptions| -> Vec<String> {
        child_specs(&entries, o, &Visible::default())
            .iter()
            .map(|s| s.label.to_string())
            .collect()
    };
    assert_eq!(names(&ViewOptions::default()).len(), 5);
    let o = ViewOptions {
        hide_dotfiles: true,
        ..Default::default()
    };
    assert!(!names(&o).contains(&".git".to_string()));
    let o = ViewOptions {
        hide_ignored: true,
        ..Default::default()
    };
    assert!(!names(&o).contains(&"target".to_string()));
}

#[test]
fn symlinked_folders_are_leaves() {
    let mut link = entry("link", EntryKind::Directory);
    link.symlink = true;
    let specs = child_specs(
        &[link, entry("d", EntryKind::Directory)],
        &ViewOptions::default(),
        &Visible::default(),
    );
    assert!(matches!(
        specs[0].kind,
        nerve_ui::components::tree::NodeKind::Leaf
    ));
    assert!(matches!(
        specs[1].kind,
        nerve_ui::components::tree::NodeKind::Branch { loaded: false }
    ));
}

#[test]
fn paging_watches_the_last_loaded_entries() {
    let entries: Vec<Entry> = (0..100)
        .map(|i| entry(&format!("f{i}"), EntryKind::File))
        .collect();
    let triggers: Vec<&str> = paging_triggers(&entries).collect();
    assert_eq!(triggers.len(), 30);
    assert_eq!(triggers[0], "f99");
    assert_eq!(triggers[29], "f70");
}
