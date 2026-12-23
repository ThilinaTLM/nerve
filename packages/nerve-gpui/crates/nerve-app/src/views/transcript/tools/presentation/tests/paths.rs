use super::*;

#[test]
fn roots_join_and_compare_distinctly() {
    for (root, joined) in [
        ("/", "/child"),
        ("C:\\", "C:\\child"),
        ("C:/", "C:/child"),
        ("\\\\server\\share", "\\\\server\\share\\child"),
        ("//server/share", "//server/share/child"),
    ] {
        assert_eq!(join_local_path(root, "child"), joined);
    }
    assert_eq!(join_local_path("/", ""), "/");
    assert_eq!(join_local_path("C:", "child"), "C:child");
    assert_eq!(normalize_path_for_compare("/"), "/");
    assert_eq!(normalize_path_for_compare("C:\\"), "c:/");
    assert_ne!(
        normalize_path_for_compare("/"),
        normalize_path_for_compare("")
    );
}

#[test]
fn relative_paths() {
    let rel = |p: &str, c: &str| relative_path_for_display(p, c).unwrap();
    assert_eq!(rel("/child", "/"), "child");
    assert_eq!(rel("C:\\child", "C:/"), "child");
    assert_eq!(rel("C:/child", "C:"), "C:/child");
    assert_eq!(rel("/child", ""), "/child");
    assert_eq!(rel("//server/share/child", "//server/share/"), "child");
    assert_eq!(
        rel("//server/share-other/child", "//server/share"),
        "//server/share-other/child"
    );
    assert_eq!(rel("/work/repo/src/a.rs", "/work/repo"), "src/a.rs");
    assert_eq!(rel("/work/repo", "/work/repo"), ".");
}

#[test]
fn unc_paths_compare_case_insensitively_without_matching_siblings() {
    let rel = |p: &str, c: &str| relative_path_for_display(p, c).unwrap();
    assert_eq!(
        rel(
            r"\\server\share\repo\src\App.svelte",
            r"\\SERVER\Share\Repo"
        ),
        "src/App.svelte"
    );
    assert_eq!(
        rel(
            r"\\server\share\repo-old\App.svelte",
            r"\\server\share\repo"
        ),
        "//server/share/repo-old/App.svelte"
    );
}

#[test]
fn resolves_without_prefixing_absolute_paths() {
    assert_eq!(
        resolve_display_path("src/App.svelte", r"C:\Users\me\repo").as_deref(),
        Some(r"C:\Users\me\repo\src\App.svelte")
    );
    assert_eq!(
        resolve_display_path(r"C:\Users\me\repo\src\App.svelte", r"C:\Users\me\repo").as_deref(),
        Some(r"C:\Users\me\repo\src\App.svelte")
    );
}

#[test]
fn text_preview_keeps_head_and_tail() {
    let text = (0..40)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let trimmed = trim_text_preview(&text, 2, 1, 260);
    assert!(trimmed.trimmed);
    assert_eq!(
        trimmed.text,
        "line 0\nline 1\n… 37 lines / 287 chars omitted …\nline 39"
    );
}
