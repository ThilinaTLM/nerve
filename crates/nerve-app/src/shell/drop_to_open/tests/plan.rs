use super::*;

fn item(path: &str, folder: bool) -> Item {
    Item {
        path: path.into(),
        folder,
    }
}

#[test]
fn a_file_offers_its_folder_and_a_known_folder_is_switched_to() {
    let known =
        |path: &Path| (path == Path::new("/a/p")).then(|| ("proj_1".into(), "P".to_string()));
    let file = plan(&[item("/a/p/main.rs", false)], known);
    assert_eq!(file.title, "Open the containing folder?");
    assert_eq!(file.rows[0].project.as_deref(), Some("proj_1"));
    assert_eq!(plan(&[item("/a/p", true)], known).title, "Switch to P?");
}

#[test]
fn only_folders_among_several_can_be_picked() {
    let none = |_: &Path| None;
    let several = plan(&[item("/a/f", false), item("/a/d", true)], none);
    assert_eq!(several.rows.len(), 1);
    assert_eq!(several.rows[0].name, "d");
    let files = plan(&[item("/a/f", false), item("/a/g", false)], none);
    assert!(files.rows.is_empty());
}
