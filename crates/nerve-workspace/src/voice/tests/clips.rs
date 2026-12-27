use super::*;

fn clip() -> DictationClip {
    DictationClip {
        created_at_ms: 1_796_724_923_000,
        audio: b"audio".to_vec(),
        extension: "wav",
        duration_ms: 1500.0,
        provider: "local",
        model: "model".to_owned(),
        pack_version: None,
        raw_text: Some("nerve kit".to_owned()),
        text: Some("NerveKit".to_owned()),
        vocabulary_terms: 1,
        languages: vec!["en".to_owned()],
        error: None,
    }
}

#[tokio::test]
async fn writes_the_audio_and_its_metadata_as_a_named_pair() {
    let home = tempfile::tempdir().expect("home");
    let folder = home.path().join("dictate-clips");
    write(folder.clone(), "1.2.3".to_owned(), clip())
        .await
        .expect("written");
    let mut names: Vec<String> = std::fs::read_dir(&folder)
        .expect("folder")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    let id = names[0].strip_suffix(".json").expect("metadata first");
    assert_eq!(names[1], format!("{id}.wav"));
    assert_eq!(
        std::fs::read(folder.join(&names[1])).expect("audio"),
        b"audio"
    );
    let meta: serde_json::Value =
        serde_json::from_slice(&std::fs::read(folder.join(&names[0])).expect("metadata"))
            .expect("json");
    assert_eq!(meta["id"], id);
    assert_eq!(meta["nerveVersion"], "1.2.3");
    assert_eq!(meta["rawText"], "nerve kit");
    assert_eq!(meta["durationMs"], 1500);
}

#[tokio::test]
async fn a_folder_that_cannot_be_made_is_an_error_for_the_caller_to_log() {
    let home = tempfile::tempdir().expect("home");
    let file = home.path().join("file");
    std::fs::write(&file, "x").expect("file");
    write(file.join("clips"), "1".to_owned(), clip())
        .await
        .expect_err("not a folder");
}
