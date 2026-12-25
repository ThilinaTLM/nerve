use super::super::testing::fixture;
use super::*;

#[tokio::test]
async fn a_conversation_is_created_resolved_and_edited() {
    let f = fixture().await;
    let id = "c1";
    let defaults = f.service.capture_defaults("p").await.unwrap();
    let document = f.document("coding").await;
    f.service
        .create_conversation(id, &document, defaults.fence.clone())
        .await
        .unwrap();
    let captured = f.service.capture_effective(id).await.unwrap();
    assert!(captured.fence.is_current());
    let settings = captured.view.settings().unwrap().clone();
    assert_eq!(settings["model"]["modelId"], "m");
    assert_eq!(f.service.summary(id)["agentProfile"], "coding");
    let layer = captured.view.conversation_document().unwrap().clone();
    let mutation = json!({
        "expectedRevision": layer.revision, "expectedDigest": layer.digest,
        "changes": {"reasoningLevel": "high"}, "resets": [],
    });
    let target = f.service.target(id).await.unwrap();
    f.service.save(&target, &mutation).await.unwrap();
    assert!(!captured.fence.is_current());
    let settings = f.service.effective(id).await.unwrap();
    assert_eq!(settings.settings().unwrap()["reasoningLevel"], "high");
    // The same revision twice is a conflict.
    let error = f.service.save(&target, &mutation).await.unwrap_err();
    assert_eq!(error, ConfigError::Conflict);
    f.service
        .configure_context(id, &json!({"instructions": "short"}))
        .await
        .unwrap();
    assert_eq!(
        f.service.context(id).await.unwrap().unwrap(),
        json!({"instructions": "short", "systemPrompt": null})
    );
    f.service.forget_conversation(id);
    assert!(!captured.fence.is_current());
}

#[tokio::test]
async fn an_untrusted_project_file_contributes_nothing() {
    let f = fixture().await;
    let path = f.project.join(".nerve/config/agent.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "{\"version\":2,\"schemaVersion\":1,\"revision\":1,\"overrides\":{\"reasoningLevel\":\"high\"}}",
    )
    .unwrap();
    let defaults = f.service.capture_defaults("p").await.unwrap();
    assert_eq!(defaults.project, json!({}));
}

#[tokio::test]
async fn creation_preferences_store_only_differences() {
    let f = fixture().await;
    let current = f.service.load_creation(&Target::User).await.unwrap();
    let digest = current.loaded().unwrap().digest.clone();
    let saved = f
        .service
        .save_creation(
            &Target::User,
            &json!({
                "expectedRevision": 0, "expectedDigest": digest,
                "changes": {"defaultAgentProfile": "coding"}, "resets": [],
            }),
        )
        .await
        .unwrap();
    assert_eq!(saved.value.document["overrides"], json!({}));
}
