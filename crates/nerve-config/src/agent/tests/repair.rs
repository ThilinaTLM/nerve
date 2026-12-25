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
