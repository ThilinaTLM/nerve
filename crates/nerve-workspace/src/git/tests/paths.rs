//! Unix only: it needs symbolic links.
#![cfg(unix)]

use super::*;

#[cfg(unix)]
#[test]
fn containment_follows_links_also_below_what_does_not_exist_yet() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("sub")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.path().join("out")).unwrap();
    let inside = |child: &str| relative_inside(root.path(), &root.path().join(child));
    assert_eq!(inside("sub").as_deref(), Some("sub"));
    assert_eq!(inside("sub/new/clone").as_deref(), Some("sub/new/clone"));
    assert_eq!(inside(""), None);
    assert_eq!(inside("out"), None);
    assert_eq!(inside("out/new-clone"), None);
    assert!(same(&root.path().join("sub"), &root.path().join("sub/.")));
}
