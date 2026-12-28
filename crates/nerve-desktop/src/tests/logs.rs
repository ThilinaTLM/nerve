use super::*;

#[test]
fn logging_follows_the_variable_then_the_home() {
    let home = tempfile::tempdir().unwrap();
    assert!(!enabled(home.path(), None));
    std::fs::create_dir(home.path().join("config")).unwrap();
    std::fs::write(
        home.path().join("config/daemon.json"),
        r#"{"diagnostics":{"loggingEnabled":true}}"#,
    )
    .unwrap();
    assert!(enabled(home.path(), None));
    assert!(!enabled(home.path(), Some("0".into())));
}

#[test]
fn records_have_the_server_log_shape() {
    let home = tempfile::tempdir().unwrap();
    let mut fields = serde_json::Map::new();
    fields.insert("conversation_id".into(), "conv_1".into());
    fields.insert("attempt".into(), 2.into());
    let record = Record {
        level: Level::WARN,
        target: "nerve_client::daemon".into(),
        message: "slow".into(),
        fields,
    };
    append(home.path(), stored(record));
    let file = std::fs::read_dir(home.path().join("logs"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert!(file.file_name().to_string_lossy().starts_with("desktop-"));
    let line = std::fs::read_to_string(file.path()).unwrap();
    let record: nerve_client::contracts::ApplicationLogRecord =
        serde_json::from_str(line.trim()).unwrap();
    assert_eq!(record.component, "daemon");
    assert_eq!(record.message, "slow");
    assert_eq!(record.source.as_str(), "desktop");
    assert_eq!(record.conversation_id.as_deref(), Some("conv_1"));
    assert_eq!(record.context.unwrap()["attempt"], 2);
}

#[test]
fn only_nerves_records_are_kept() {
    assert!(kept(&Level::WARN, "nerve_app::hub"));
    assert!(!kept(&Level::WARN, "blade"));
    assert!(!kept(&Level::INFO, "nerve_app::hub"));
    assert!(kept(&Level::INFO, "nerve_client::supervisor"));
}
