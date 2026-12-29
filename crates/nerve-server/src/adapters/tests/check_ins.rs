use super::*;
use nerve_storage::paths::HomePaths;
use serde_json::{Value, json};

fn minutes(count: u64) -> Duration {
    Duration::from_secs(count * 60)
}

#[tokio::test]
async fn an_older_home_uses_the_defaults_and_a_change_applies_at_once() {
    let home = tempfile::tempdir().unwrap();
    let paths = HomePaths::new(home.path());
    let settings = HomeSettings::new(HomePaths::new(home.path()));
    settings.load(true).await.unwrap();
    // As a home from before check-ins has it.
    let text = std::fs::read_to_string(&paths.ui_config).unwrap();
    let mut ui: Value = serde_json::from_str(&text).unwrap();
    ui.as_object_mut().unwrap().remove("checkIns").unwrap();
    std::fs::write(&paths.ui_config, ui.to_string()).unwrap();
    settings.reread().await;

    let source = CheckIns(settings.clone());
    let times = source.check_in_times().unwrap();
    assert_eq!(times.command, minutes(20));
    assert_eq!(times.subagent_silent, minutes(10));
    assert_eq!(times.subagent_run, minutes(30));

    let mut patch = json!({ "checkIns": {
        "enabled": true, "commandMinutes": 45, "subagentSilentMinutes": 5, "subagentRunMinutes": 60,
    } });
    settings.patch_settings(patch.clone()).await.unwrap();
    assert_eq!(source.check_in_times().unwrap().command, minutes(45));
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(&paths.ui_config).unwrap()).unwrap();
    assert_eq!(saved["checkIns"], patch["checkIns"]);

    patch["checkIns"]["enabled"] = false.into();
    settings.patch_settings(patch).await.unwrap();
    assert_eq!(source.check_in_times(), None);
}
