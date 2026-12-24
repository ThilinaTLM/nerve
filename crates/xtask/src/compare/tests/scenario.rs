use super::*;

#[test]
fn includes_come_first_and_their_rules_last() {
    let directory = std::env::temp_dir().join(format!("nerve-scenario-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("directory");
    std::fs::write(
        directory.join("_base.json5"),
        r#"{ steps: [{ release: "a" }], provider: [{ respond: { text: ["base"] } }] }"#,
    )
    .expect("base");
    std::fs::write(
        directory.join("case.json5"),
        r#"{ include: ["_base.json5"], steps: [{ rpc: { method: "x.y" } }],
             provider: [{ times: 1, respond: { text: ["own"] } }] }"#,
    )
    .expect("case");
    let scenario = load(&directory.join("case.json5"), &directory).expect("scenario");
    assert_eq!(scenario.name, "case");
    assert_eq!(scenario.provider[0].respond.text, ["own"]);
    let mut called = Vec::new();
    operations(&scenario.steps, &mut called);
    assert_eq!(called, ["x.y"]);
    assert_eq!(scenario.steps.len(), 2);
    assert_eq!(all(&directory).len(), 1);
    std::fs::remove_dir_all(directory).ok();
}

#[test]
fn too_wide_and_unexplained_approvals_are_refused() {
    let approval = |at: &str, kind: &str| Approval {
        at: at.into(),
        kind: kind.into(),
        reason: "why".into(),
        reference: "01".into(),
        approved_by: None,
    };
    assert!(check_approval(&approval("replies/**", "changed")).is_err());
    assert!(check_approval(&approval("replies/1/error", "drop")).is_err());
    assert!(check_approval(&approval("replies/1/error", "changed")).is_ok());
}
