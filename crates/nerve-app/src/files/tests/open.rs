use super::*;

#[test]
fn paths_inside_the_project_become_relative() {
    assert_eq!(project_path("/p/app", "/p/app/src/a.rs"), "src/a.rs");
    assert_eq!(project_path("/p/app/", "/p/app/a.rs"), "a.rs");
    assert_eq!(
        project_path("C:\\p\\app", "C:\\p\\app\\src\\a.rs"),
        "src/a.rs"
    );
    // Agents and tools spell the drive and the case as they like.
    assert_eq!(project_path(r"C:\P\App", "c:/p/app/Src/a.rs"), "Src/a.rs");
    assert_eq!(project_path(r"\\nas\team", r"\\NAS\team\a.rs"), "a.rs");
    assert_eq!(project_path(r"C:\", r"C:\a.rs"), "a.rs");
    assert_eq!(project_path("/p/App", "/p/app/a.rs"), "/p/app/a.rs");
    // A sibling with the same prefix is outside.
    assert_eq!(project_path("/p/app", "/p/app2/a.rs"), "/p/app2/a.rs");
    assert_eq!(project_path("/p/app", "src/a.rs"), "src/a.rs");
}
