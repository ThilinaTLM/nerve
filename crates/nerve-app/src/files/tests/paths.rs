use super::*;

#[test]
fn parents_and_names() {
    assert_eq!(parent_path("a/b/c.rs"), "a/b");
    assert_eq!(parent_path("c.rs"), "");
    assert_eq!(base_name("a/b/c.rs"), "c.rs");
    assert_eq!(join_path("", "x"), "x");
    assert_eq!(join_path("a", "x"), "a/x");
}

#[test]
fn descendants_need_a_separator() {
    assert!(is_same_or_descendant("a/b", "a"));
    assert!(is_same_or_descendant("a", "a"));
    assert!(!is_same_or_descendant("ab", "a"));
    assert!(is_same_or_descendant("anything", ""));
}

#[test]
fn retargets_only_the_moved_subtree() {
    assert_eq!(retarget_path("a", "a", "b"), "b");
    assert_eq!(retarget_path("a/x/y", "a", "b/a"), "b/a/x/y");
    assert_eq!(retarget_path("ab/x", "a", "b"), "ab/x");
}

#[test]
fn duplicates_get_the_first_free_copy_name() {
    let taken: std::collections::HashSet<String> = ["a.rs", "a copy.rs", "a copy 2.rs"]
        .map(String::from)
        .into();
    assert_eq!(duplicate_name("a.rs", false, &taken), "a copy 3.rs");
    assert_eq!(duplicate_name("b.rs", false, &taken), "b copy.rs");
    assert_eq!(duplicate_name(".env", false, &taken), ".env copy");
    // A folder's dots are part of its name.
    assert_eq!(duplicate_name("v1.2", true, &taken), "v1.2 copy");
}

#[test]
fn nested_paths_travel_with_their_folder() {
    let paths: Vec<String> = ["a/b", "a", "c", "a/b/d", "c"].map(String::from).into();
    assert_eq!(top_level_paths(&paths), ["a", "c"]);
}

#[test]
fn operation_errors_are_described() {
    assert_eq!(
        describe_operation_error("request failed: PROJECT_ENTRY_EXISTS"),
        "An item with that name already exists there."
    );
    assert_eq!(describe_operation_error("boom"), "boom");
    assert_eq!(describe_operation_error(" "), "The file operation failed.");
}

#[test]
fn absolute_paths_follow_the_root_that_they_are_on() {
    assert_eq!(join_native(r"C:\proj", "src/a.rs"), r"C:\proj\src\a.rs");
    assert_eq!(join_native(r"C:\", "a.rs"), r"C:\a.rs");
    assert_eq!(join_native(r"\\host\share", "a/b"), r"\\host\share\a\b");
    assert_eq!(join_native("/work/p/", "src/a.rs"), "/work/p/src/a.rs");
    assert_eq!(join_native("/", "a"), "/a");
    assert_eq!(join_native("/work/p", ""), "/work/p");
    // A backslash can be part of a Unix name.
    assert_eq!(native(r"/work/a\b/c"), r"/work/a\b/c");
}

#[test]
fn absolute_paths_are_known_from_any_system() {
    for path in ["/a", "C:/a", r"c:\a", r"\\nas\team"] {
        assert!(is_absolute(path), "{path}");
    }
    for path in ["", "src/a.rs", "C:a", "é:/a", r"src\a.rs"] {
        assert!(!is_absolute(path), "{path}");
    }
}
