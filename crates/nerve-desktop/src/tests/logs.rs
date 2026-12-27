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
    append(home.path(), "warn", "daemon", "slow", None);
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
}

#[test]
fn only_nerves_records_are_kept() {
    assert_eq!(
        kept(log::Level::Warn, "nerve_app::hub"),
        Some(("warn", "hub"))
    );
    assert_eq!(kept(log::Level::Warn, "blade"), None);
    assert_eq!(kept(log::Level::Info, "nerve_app::hub"), None);
    assert_eq!(
        kept(log::Level::Info, "nerve_client::supervisor"),
        Some(("info", "supervisor"))
    );
}
