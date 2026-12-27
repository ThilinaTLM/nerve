use super::*;

#[test]
fn folders_come_first_and_the_first_file_is_the_top_row() {
    let (levels, first) = levels([
        "README.md",
        "src/b.rs",
        "src/ui/A.rs",
        "src/a.rs",
        "docs/x.md",
    ]);
    let shown: Vec<(Option<FileKey>, Vec<String>)> = levels
        .into_iter()
        .map(|(parent, children)| {
            (
                parent,
                children.iter().map(|c| c.label.to_string()).collect(),
            )
        })
        .collect();
    let folder = |path: &str| Some(FileKey::Folder(path.into()));
    let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(
        shown,
        [
            (None, names(&["docs", "src", "README.md"])),
            (folder("docs"), names(&["x.md"])),
            (folder("src"), names(&["ui", "a.rs", "b.rs"])),
            (folder("src/ui"), names(&["A.rs"])),
        ]
    );
    assert_eq!(first.as_deref(), Some("docs/x.md"));
}
