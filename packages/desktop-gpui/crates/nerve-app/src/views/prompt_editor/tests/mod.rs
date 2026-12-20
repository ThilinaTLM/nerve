use super::*;

#[test]
fn launch_mentions_use_the_definition_name_and_command() {
    let launches = HashMap::from([(
        "launchdef_1".to_string(),
        LaunchChip {
            label: "Web app".to_string(),
            title: "pnpm dev".to_string(),
        },
    )]);

    let atoms = mention_atoms("run @launch:launchdef_1 now", &launches);

    assert_eq!(atoms.len(), 1);
    assert_eq!(atoms[0].label.as_ref(), "Web app");
    assert_eq!(
        atoms[0].title.as_deref().map(AsRef::as_ref),
        Some("pnpm dev")
    );
}

#[test]
fn unresolved_launch_mentions_keep_the_id_and_token_title() {
    let launches = HashMap::new();

    let atoms = mention_atoms("@launch:launchdef_missing and @src/main.rs", &launches);

    assert_eq!(atoms.len(), 2);
    assert_eq!(atoms[0].label.as_ref(), "launchdef_missing");
    assert_eq!(
        atoms[0].title.as_deref().map(AsRef::as_ref),
        Some("launch:launchdef_missing")
    );
    assert_eq!(atoms[1].label.as_ref(), "main.rs");
}
