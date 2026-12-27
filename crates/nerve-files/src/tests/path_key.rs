use super::*;

fn windows(path: &str) -> String {
    path_key_as(path, PathStyle::Windows).expect("absolute")
}

fn posix(path: &str) -> String {
    path_key_as(path, PathStyle::Posix).expect("absolute")
}

#[test]
fn windows_spellings_share_one_identity() {
    for (node, native) in [
        ("C:\\Work\\Repo\\.git", "\\\\?\\c:\\work\\repo\\.git"),
        ("c:/WORK/REPO/.git/", "C:\\work\\repo\\.GIT"),
        (
            "\\\\Server\\Share\\Repo\\.git",
            "\\\\?\\UNC\\server\\share\\repo\\.git",
        ),
        (
            "//?/UNC/SERVER/SHARE/Repo/.git/",
            "//server/share/repo/.git",
        ),
        ("\\\\?\\D:\\Work\\Repo\\..\\Repo\\.git", "d:/work/repo/.git"),
    ] {
        assert_eq!(windows(node), windows(native), "{node}");
    }
    for (path, key) in [
        ("C:\\", "c:/"),
        ("C:////", "c:/"),
        ("\\\\?\\C:\\", "c:/"),
        ("\\\\Server\\Share\\", "//server/share"),
        ("\\\\?\\UNC\\Server\\Share\\", "//server/share"),
    ] {
        assert_eq!(windows(path), key, "{path}");
    }
    assert_ne!(windows("C:\\repo"), windows("D:\\repo"));
    assert_ne!(windows("C:\\repo"), windows("\\\\server\\share\\repo"));
}

#[test]
fn posix_keeps_case_spelling_and_backslashes() {
    assert_ne!(posix("/Repo"), posix("/repo"));
    assert_ne!(posix("/repo\\name"), posix("/repo/name"));
    assert_ne!(posix("/caf\u{e9}"), posix("/cafe\u{301}"));
    assert_eq!(posix("/repo/a/../.git/"), "/repo/.git");
    assert_eq!(posix("/"), "/");
    assert_eq!(
        path_key_as("git-network:1", PathStyle::Windows),
        Err(RelativePath)
    );
    assert_eq!(
        path_key_as("native-git-read:1", PathStyle::Posix),
        Err(RelativePath)
    );
}

#[test]
fn relative_path_keeps_the_child_spelling() {
    let inside =
        |parent, child, style| relative_path_inside(parent, child, style).expect("absolute");
    assert_eq!(
        inside("d:/work", "\\\\?\\D:\\Work\\Sub\\Repo", PathStyle::Windows).as_deref(),
        Some("Sub/Repo")
    );
    assert_eq!(
        inside("/a", "/a/b/c/", PathStyle::Posix).as_deref(),
        Some("b/c")
    );
    assert_eq!(inside("/", "/a", PathStyle::Posix).as_deref(), Some("a"));
    assert_eq!(inside("/a", "/a", PathStyle::Posix), None);
    assert_eq!(inside("/a", "/ab", PathStyle::Posix), None);
    assert_eq!(inside("/a/b", "/a", PathStyle::Posix), None);
}
