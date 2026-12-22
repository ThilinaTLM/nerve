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

/// The web's `dictation-readiness.test.ts`, and what a click does with it.
#[test]
fn the_mic_records_only_what_can_be_transcribed() {
    use super::readiness::{MicStart, mic_start, setup_title};
    let not_ready = |reason: &str| serde_json::json!({ "ready": false, "reason": reason });
    let ready = serde_json::json!({ "ready": true });
    assert_eq!(mic_start(Some(&ready)), MicStart::Record);
    assert_eq!(mic_start(None), MicStart::Ask);
    for (reason, title) in [
        ("off", "Set up dictation"),
        ("model_not_installed", "Set up dictation"),
        ("unsupported_platform", "Set up dictation"),
        ("chatgpt_not_connected", "Connect ChatGPT for dictation"),
        ("model_downloading", "Dictation model is downloading"),
    ] {
        let state = not_ready(reason);
        assert_eq!(setup_title(&state), Some(title));
        assert_eq!(mic_start(Some(&state)), MicStart::OpenSettings);
    }
}
