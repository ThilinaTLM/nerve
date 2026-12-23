use super::*;
use crate::files::cache::{Entry, EntryKind, LoadRequest, Loaded};

fn entry(path: &str, kind: EntryKind) -> Entry {
    Entry {
        path: path.into(),
        name: path.rsplit('/').next().unwrap().into(),
        kind,
        symlink: false,
        ignored: None,
    }
}

fn dir(path: &str) -> Entry {
    entry(path, EntryKind::Directory)
}

fn load(cache: &mut ProjectCache, path: &str, request: &LoadRequest, entries: Vec<Entry>) {
    let loaded = Loaded {
        entries,
        next_cursor: None,
        pages: 1,
    };
    assert!(cache.directory_mut(path).finish(request, loaded));
}

/// Opens `path` as the panel does and lists `entries` in it.
fn open(cache: &mut ProjectCache, path: &str, entries: Vec<Entry>) {
    let (_, request) = cache.expand(path).expect("a first load");
    load(cache, path, &request, entries);
}

#[test]
fn opening_a_folder_opens_the_chain_below_it() {
    let (mut cache, mut chains) = (ProjectCache::default(), Chains::default());
    let options = ViewOptions::default();
    let (_, request) = cache.expand("a").unwrap();
    chains.follow("a");
    assert!(chains.advance(&cache, &options).is_empty(), "still loading");
    load(&mut cache, "a", &request, vec![dir("a/b")]);
    assert_eq!(chains.advance(&cache, &options), ["a/b"]);
    open(&mut cache, "a/b", vec![dir("a/b/c")]);
    assert_eq!(chains.advance(&cache, &options), ["a/b/c"]);
    let files = vec![dir("a/b/c/d"), entry("a/b/c/e", EntryKind::File)];
    open(&mut cache, "a/b/c", files);
    assert!(chains.advance(&cache, &options).is_empty());
    // Closing the row later is not undone by the next change.
    cache.collapse("a/b/c");
    assert!(chains.advance(&cache, &options).is_empty());
}

#[test]
fn only_a_single_visible_folder_continues_the_chain() {
    let follow = |entries: Vec<Entry>, options: &ViewOptions| {
        let (mut cache, mut chains) = (ProjectCache::default(), Chains::default());
        chains.follow("a");
        open(&mut cache, "a", entries);
        chains.advance(&cache, options)
    };
    let all = ViewOptions::default();
    assert!(follow(vec![entry("a/f", EntryKind::File)], &all).is_empty());
    let mut link = dir("a/link");
    link.symlink = true;
    assert!(follow(vec![link], &all).is_empty());
    let with_dotfile = vec![entry("a/.keep", EntryKind::File), dir("a/b")];
    assert!(follow(with_dotfile.clone(), &all).is_empty());
    let hide_dotfiles = ViewOptions {
        hide_dotfiles: true,
        ..all
    };
    assert_eq!(follow(with_dotfile, &hide_dotfiles), ["a/b"]);
}

#[test]
fn a_folder_closed_while_loading_opens_nothing() {
    let (mut cache, mut chains) = (ProjectCache::default(), Chains::default());
    let (_, request) = cache.expand("a").unwrap();
    chains.follow("a");
    cache.collapse("a");
    load(&mut cache, "a", &request, vec![dir("a/b")]);
    assert!(chains.advance(&cache, &ViewOptions::default()).is_empty());
}
