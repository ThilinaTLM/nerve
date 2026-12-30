use super::*;

#[test]
fn a_record_becomes_a_line_without_secrets() {
    let home = tempfile::tempdir().unwrap();
    let now = "2026-12-30T10:00:00Z".parse().unwrap();
    let mut fields = Map::new();
    fields.insert("conversation_id".into(), "conv_1".into());
    fields.insert("access_token".into(), "abc".into());
    let record = Record {
        level: Level::WARN,
        target: "nerve_client::daemon".into(),
        message: "slow".into(),
        fields,
    };
    append(home.path(), "desktop", record, now).unwrap();
    let text = std::fs::read_to_string(home.path().join("desktop-2026-12-30.jsonl")).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(text.trim()).unwrap(),
        json!({
            "ts": "2026-12-30T10:00:00.000Z",
            "level": "warn",
            "component": "nerve_client::daemon",
            "message": "slow",
            "fields": { "conversation_id": "conv_1", "access_token": "[Redacted]" },
        })
    );
}

#[test]
fn only_nerves_problems_and_the_named_steps_are_kept() {
    let log = FileLog::new("desktop", &["nerve_client::supervisor"]);
    assert!(log.keeps(&Level::WARN, "nerve_app::hub"));
    assert!(!log.keeps(&Level::WARN, "blade"));
    assert!(!log.keeps(&Level::INFO, "nerve_app::hub"));
    assert!(log.keeps(&Level::INFO, "nerve_client::supervisor"));
}

#[test]
fn pruning_removes_only_old_dated_logs() {
    let home = tempfile::tempdir().unwrap();
    let kept = [
        "access-audit.jsonl",
        "application-2026-12-16.jsonl",
        "performance-20261230T044841972Z-daemon-1.jsonl",
        "startup.jsonl",
    ];
    let removed = [
        "application-2026-12-15.jsonl",
        "desktop-2026-01-01.jsonl",
        "performance-20261201T044841972Z-daemon-1.jsonl",
    ];
    for name in kept.iter().chain(&removed) {
        std::fs::write(home.path().join(name), "").unwrap();
    }
    let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    prune_before(home.path(), 14, today).unwrap();
    let mut left: Vec<_> = std::fs::read_dir(home.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, kept);
    prune_before(&home.path().join("missing"), 14, today).unwrap();
}
