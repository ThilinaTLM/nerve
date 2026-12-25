use super::*;
use crate::agent::testing::fixture;

#[tokio::test]
async fn a_broken_file_is_replaced_by_exactly_what_was_previewed() {
    let f = fixture().await;
    let target = DocumentTarget::Agent(Target::User);
    let path = f.service.files().paths.user_config_dir().join("agent.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{broken\xff").unwrap();
    let replacement = json!({"schemaVersion": 1, "revision": 0, "overrides": {}});
    let preview = f
        .service
        .repair_preview(&target, &replacement, None)
        .await
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"{broken\xff");
    let mut apply = RepairApply {
        target,
        source_digest: preview["sourceDigest"].as_str().unwrap().into(),
        candidate_digest: preview["candidateDigest"].as_str().unwrap().into(),
        candidate_version: 1,
        candidate: replacement,
        target_profile: None,
    };
    let saved = f.service.repair_apply(&apply).await.unwrap();
    let backup = saved["backupPath"].as_str().unwrap();
    assert_eq!(std::fs::read(backup).unwrap(), b"{broken\xff");
    assert_eq!(f.service.repair_apply(&apply).await.unwrap(), saved);
    apply.candidate_digest = "0".repeat(64);
    assert!(f.service.repair_apply(&apply).await.is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn a_repair_backs_up_privately_and_never_overwrites_a_later_edit() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture().await;
    let target = DocumentTarget::Agent(Target::User);
    let path = f.service.files().paths.user_config_dir().join("agent.json");
    let original = r#"{"schemaVersion":1,"revision":2,"overrides":{},"unknown":"do-not-log"}"#;
    crate::agent::testing::put(&path, &json!(original));
    f.service.reload(&Target::User, false, None).await.unwrap();
    let replacement = json!({"schemaVersion": 1, "revision": 0, "overrides": {}});
    let preview = f
        .service
        .repair_preview(&target, &replacement, None)
        .await
        .unwrap();
    let changed = preview["changedPaths"].as_array().unwrap();
    assert!(changed.contains(&json!("/unknown")), "{changed:?}");
    let quarantine = f.service.files().paths.home.join("quarantine/settings");
    assert!(!quarantine.exists());
    let apply = RepairApply {
        target,
        source_digest: preview["sourceDigest"].as_str().unwrap().into(),
        candidate_digest: preview["candidateDigest"].as_str().unwrap().into(),
        candidate_version: 1,
        candidate: replacement,
        target_profile: None,
    };
    let saved = f.service.repair_apply(&apply).await.unwrap();
    let backup = saved["backupPath"].as_str().unwrap();
    let mode = std::fs::metadata(backup).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let receipt = saved["receiptPath"].as_str().unwrap();
    assert!(
        !std::fs::read_to_string(receipt)
            .unwrap()
            .contains("do-not-log")
    );
    let edited = format!("{} ", std::fs::read_to_string(&path).unwrap());
    std::fs::write(&path, &edited).unwrap();
    assert!(f.service.repair_apply(&apply).await.is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
}

#[tokio::test]
async fn a_missing_conversation_needs_a_profile_target_and_no_applied_snapshot_is_forged() {
    let f = fixture().await;
    let scope = f.service.target("c").await.unwrap();
    let target = DocumentTarget::Agent(scope.clone());
    let replacement =
        json!({"schemaVersion": 1, "revision": 1, "appliedProfile": null, "overrides": {}});
    let refused = f.service.repair_preview(&target, &replacement, None).await;
    assert!(refused.is_err());
    let read = f
        .service
        .read_profile(&Target::User, "coding", false)
        .await
        .unwrap();
    let digest = read["profile"]["digest"].as_str().unwrap().to_owned();
    let chosen = ("coding".to_owned(), digest);
    let apply_preview = async |preview: Value, chosen: Option<(String, String)>| {
        let apply = RepairApply {
            target: target.clone(),
            source_digest: preview["sourceDigest"].as_str().unwrap().into(),
            candidate_digest: preview["candidateDigest"].as_str().unwrap().into(),
            candidate_version: 1,
            candidate: replacement.clone(),
            target_profile: chosen,
        };
        f.service.repair_apply(&apply).await.unwrap()
    };
    let preview = f
        .service
        .repair_preview(&target, &replacement, Some(&chosen))
        .await
        .unwrap();
    assert!(preview["candidate"]["appliedProfile"]["instructions"].is_string());
    let saved = apply_preview(preview, Some(chosen)).await;
    assert_eq!(saved["status"], "saved");
    assert!(f.service.effective("c").await.unwrap().settings().is_some());

    let path = f.agent_path("c");
    let mut document: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    document["lastTransition"] = json!({"id": "old-approval", "kind": "plan-approval"});
    crate::agent::testing::put(&path, &document);
    f.service.reload(&scope, false, None).await.unwrap();
    let preview = f
        .service
        .repair_preview(&target, &document, None)
        .await
        .unwrap();
    assert!(preview["candidate"].get("lastTransition").is_none());
}
