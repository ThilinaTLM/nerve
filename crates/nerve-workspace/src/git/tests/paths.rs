//! Unix only: it needs symbolic links.
#![cfg(unix)]

use super::*;

#[cfg(unix)]
#[test]
fn containment_is_decided_on_path_keys() {
    let root = Path::new("/a/repo");
    let inside = |child: &str| relative_inside(root, Path::new(child));
    assert_eq!(inside("/a/repo/.worktrees").as_deref(), Some(".worktrees"));
    assert_eq!(inside("/a/repo"), None);
    assert_eq!(inside("/a/repo..x"), None);
    assert!(same(Path::new("/a/repo/sub"), Path::new("/a/repo/sub/.")));
}
