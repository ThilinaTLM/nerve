use super::*;

#[test]
fn a_blank_nerve_home_counts_as_unset() {
    let default = user_home().join(".nerve");
    assert_eq!(resolve_home(None), default);
    assert_eq!(resolve_home(Some(" \t\u{a0}".into())), default);
    assert_eq!(
        resolve_home(Some("relative/home/".into())),
        PathBuf::from("relative/home/")
    );
}

#[test]
fn paths_are_joined_as_node_joins_them() {
    let paths = HomePaths::new("/a//b/./c/../home/");
    assert_eq!(paths.home, PathBuf::from("/a//b/./c/../home/"));
    assert_eq!(paths.sqlite, PathBuf::from("/a/b/home/data/nerve.sqlite"));
    assert_eq!(
        HomePaths::new("x").manifest,
        PathBuf::from("x/manifest.json")
    );
    assert_eq!(normalize(Path::new("../x/..")), PathBuf::from(".."));
    assert_eq!(normalize(Path::new("/..")), PathBuf::from("/"));
}

#[test]
fn id_segments_cannot_leave_their_folder() {
    assert!(is_owner_segment("01ABC_x-y"));
    for bad in ["", "..", "a/b", "a\\b", "é", "a.b"] {
        assert!(!is_owner_segment(bad), "{bad}");
    }
}
