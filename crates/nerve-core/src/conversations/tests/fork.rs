use super::fork_title;

#[test]
fn fork_titles_take_the_next_free_number_after_stripping_a_prefix() {
    let title = |title: &str, existing: &[&str]| {
        let existing: Vec<String> = existing.iter().map(|&other| other.to_owned()).collect();
        fork_title(title, &existing)
    };
    assert_eq!(title("Plan", &["Plan"]), "F1: Plan");
    assert_eq!(title("Plan", &["Plan", "F1: Plan"]), "F2: Plan");
    assert_eq!(title("F1: Plan", &["Plan", "F1: Plan"]), "F2: Plan");
    let others = ["Plan", "F2: Plan", "F1: Other", "F1: Plan B"];
    assert_eq!(title("Plan", &others), "F1: Plan");
}

#[cfg(unix)]
#[test]
fn a_link_is_copied_without_being_followed() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    std::fs::create_dir(&source).unwrap();
    std::os::unix::fs::symlink(".", source.join("loop")).unwrap();
    let target = root.path().join("target");
    super::copy(&source, &target).unwrap();
    assert!(
        std::fs::symlink_metadata(target.join("loop"))
            .unwrap()
            .is_symlink()
    );
}
