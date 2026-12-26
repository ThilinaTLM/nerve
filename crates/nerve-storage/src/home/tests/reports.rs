use super::*;

#[tokio::test]
async fn unseen_reports_are_listed_once_and_damaged_ones_skipped() {
    let home = tempfile::tempdir().unwrap();
    let reports = home.path().join("migrations/reports");
    assert!(unseen_upgrade_reports(home.path()).is_empty());
    fs::create_dir_all(&reports).unwrap();
    let report = |step: &str| {
        format!(
            r#"{{"step":"{step}","description":"d","completedAt":"t","setAside":[],"losses":[{{"reason":"r","count":1}}]}}"#
        )
    };
    for step in ["0002-b", "0001-a"] {
        fs::write(reports.join(format!("{step}.json")), report(step)).unwrap();
    }
    fs::write(reports.join("0003-c.json"), report("0004-d")).unwrap();
    fs::write(reports.join("0005-e.json"), "{").unwrap();
    fs::write(reports.join("note.json"), report("note")).unwrap();
    let steps = |home: &Path| -> Vec<String> {
        unseen_upgrade_reports(home)
            .iter()
            .map(|report| report["step"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(steps(home.path()), ["0001-a", "0002-b"]);
    // The steps write more than the released schema, which drops it.
    let extra = report("0006-f").replace(r#""count":1"#, r#""count":1,"more":2"#);
    let extra = extra.replace(r#""setAside":[]"#, r#""setAside":[],"setAsideSummary":[]"#);
    fs::write(reports.join("0006-f.json"), extra).unwrap();
    let listed = unseen_upgrade_reports(home.path()).pop().unwrap();
    assert_eq!(listed.to_string(), report("0006-f"));
    fs::remove_file(reports.join("0006-f.json")).unwrap();

    assert!(dismiss_report(home.path(), "0001-a").await.unwrap());
    assert!(!dismiss_report(home.path(), "0009-x").await.unwrap());
    assert!(!dismiss_report(home.path(), "../x").await.unwrap());
    assert_eq!(steps(home.path()), ["0002-b"]);
}
