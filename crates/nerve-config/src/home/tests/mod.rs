use super::*;

fn home(dir: &Path) -> HomeSettings {
    HomeSettings::new(HomePaths::new(dir))
}

#[tokio::test]
async fn an_invalid_document_reads_as_default_and_refuses_saves_until_reload() {
    let dir = tempfile::tempdir().unwrap();
    let settings = home(dir.path());
    settings.load(true).await.unwrap();
    let ui = settings.path(HomeDocument::Ui).to_path_buf();
    let good = std::fs::read_to_string(&ui).unwrap();
    assert!(good.ends_with("}\n"));
    std::fs::write(&ui, "{broken").unwrap();
    let documents = settings.read_all().await;
    assert_eq!(
        documents.get(HomeDocument::Ui),
        &defaults::USER_CONFIGURATION["ui"]
    );
    // A repaired file still needs an explicit reload.
    std::fs::write(&ui, &good).unwrap();
    assert_eq!(settings.health().await.len(), 1);
    let error = settings
        .save_settings(documents.settings().unwrap())
        .await
        .unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("Cannot save invalid settings: ui: ")
    );
    settings.reload(HomeDocument::Ui).await;
    assert!(settings.health().await.is_empty());
}

#[tokio::test]
async fn a_save_writes_only_changed_documents() {
    let dir = tempfile::tempdir().unwrap();
    let settings = home(dir.path());
    let documents = settings.load(true).await.unwrap();
    let daemon = settings.path(HomeDocument::Daemon).to_path_buf();
    let before = std::fs::metadata(&daemon).unwrap().modified().unwrap();
    let mut value = serde_json::to_value(documents.settings().unwrap()).unwrap();
    value["ui"]["zoomLevel"] = 2.into();
    let written = settings
        .save_settings(schema::decode(&value).unwrap())
        .await
        .unwrap();
    assert_eq!(written.get(HomeDocument::Ui)["appearance"]["zoomLevel"], 2);
    assert_eq!(
        std::fs::metadata(&daemon).unwrap().modified().unwrap(),
        before
    );
}

#[tokio::test]
async fn retired_log_settings_do_not_make_an_old_document_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let settings = home(dir.path());
    settings.load(true).await.unwrap();
    let path = settings.path(HomeDocument::Daemon).to_path_buf();
    let read = || serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap();
    let mut old = read();
    old["diagnostics"] = json!({"loggingEnabled": true, "performanceEnabled": true});
    old["logging"] = json!({"level": "warn", "retentionDays": 7, "maxBufferedLogs": 2000});
    std::fs::write(&path, old.to_string()).unwrap();

    let documents = settings.load(false).await.unwrap();
    assert!(settings.health().await.is_empty());
    let mut next = documents.settings().unwrap();
    assert_eq!(next.logging.retention_days, 7);
    next.logging.retention_days = 8;
    settings.save_settings(next).await.unwrap();
    assert_eq!(read()["logging"], json!({"retentionDays": 8}));
    assert!(read().get("diagnostics").is_none());
}

#[tokio::test]
async fn reset_quarantines_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let settings = home(dir.path());
    settings.load(true).await.unwrap();
    let error = settings.reset(HomeDocument::Daemon).await.unwrap_err();
    assert_eq!(
        error.to_string(),
        "daemon settings are no longer invalid. Reload first."
    );
    std::fs::write(settings.path(HomeDocument::Daemon), "nope").unwrap();
    settings.reset(HomeDocument::Daemon).await.unwrap();
    let entry = std::fs::read_dir(dir.path().join("quarantine/settings"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(
        std::fs::read_to_string(entry.join("payload/daemon.json")).unwrap(),
        "nope"
    );
    assert!(settings.health().await.is_empty());
}

#[tokio::test]
async fn retired_harness_documents_are_neither_read_nor_recreated() {
    let dir = tempfile::tempdir().unwrap();
    let settings = home(dir.path());
    let documents = settings.load(true).await.unwrap();
    let harness = settings
        .path(HomeDocument::Ui)
        .with_file_name("harness.json");
    assert!(!harness.exists());
    std::fs::write(&harness, "invalid retired bytes").unwrap();
    assert_eq!(settings.read_all().await, documents);
    assert!(settings.health().await.is_empty());
    let mut value = serde_json::to_value(documents.settings().unwrap()).unwrap();
    value["ui"]["zoomLevel"] = 2.into();
    let written = settings
        .save_settings(schema::decode(&value).unwrap())
        .await
        .unwrap();
    assert_eq!(written.get(HomeDocument::Ui)["appearance"]["zoomLevel"], 2);
    assert_eq!(
        std::fs::read_to_string(&harness).unwrap(),
        "invalid retired bytes"
    );
    std::fs::remove_file(&harness).unwrap();
    settings.load(true).await.unwrap();
    assert!(!harness.exists());
}

#[tokio::test]
async fn the_reason_of_a_file_that_is_not_json_says_line_and_column() {
    let dir = tempfile::tempdir().unwrap();
    let settings = home(dir.path());
    settings.load(true).await.unwrap();
    std::fs::write(dir.path().join("config/ui.json"), "{ not json").unwrap();
    let problems = settings.health().await;
    assert!(
        problems[0].reason.contains("line 1 column 3"),
        "{}",
        problems[0].reason
    );
}
