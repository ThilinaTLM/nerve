use super::*;

fn tab(repo: &str, path: &str, staged: bool) -> GitDiffTab {
    GitDiffTab {
        repo: repo.into(),
        path: path.into(),
        staged,
    }
}

#[test]
fn id_distinguishes_area_repo_and_path() {
    let a = tab(".", "src/a.rs", true);
    assert_ne!(a.id(), tab(".", "src/a.rs", false).id());
    assert_ne!(a.id(), tab("sub", "src/a.rs", true).id());
    assert_eq!(a.id(), tab(".", "src/a.rs", true).id());
}

#[test]
fn title_and_tooltip() {
    let t = tab("sub", "src/a.rs", false);
    assert_eq!(t.file_name(), "a.rs");
    assert_eq!(t.tooltip(), "sub/src/a.rs (unstaged)");
    assert_eq!(tab(".", "a.rs", true).tooltip(), "a.rs (staged)");
}
