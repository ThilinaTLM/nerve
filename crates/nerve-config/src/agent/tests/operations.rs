use super::*;
use crate::agent::testing::fixture;

#[tokio::test]
async fn a_scope_is_read_saved_and_a_stale_save_conflicts() {
    let f = fixture().await;
    let user = Target::User;
    let read = f.service.get_scope(&user).await.unwrap();
    assert_eq!(read["status"], "available", "{read}");
    let mutation = json!({
        "expectedRevision": read["source"]["revision"],
        "expectedDigest": read["source"]["digest"],
        "changes": {"reasoningLevel": "high"},
        "resets": [],
    });
    let saved = f.service.save_scope(&user, &mutation).await.unwrap();
    assert_eq!(saved["status"], "saved", "{saved}");
    let stale = f.service.save_scope(&user, &mutation).await.unwrap();
    assert_eq!(stale["status"], "conflict", "{stale}");
    let creation = f.service.get_creation(&user).await.unwrap();
    assert_eq!(creation["status"], "available", "{creation}");
}

#[tokio::test]
async fn a_failed_baseline_names_only_the_documents_it_depends_on() {
    let f = crate::agent::testing::fixture().await;
    let project = Target::Project("p".into());
    let codes = |answer: &Value| -> Vec<(String, String)> {
        answer["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|issue| {
                (
                    issue["scope"].as_str().unwrap().to_owned(),
                    issue["code"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    // No stored health: a retry answer that is scoped to what was asked.
    let answer = f
        .service
        .unavailable_dependencies(&Target::User, "agent", "/x");
    assert_eq!(answer["status"], "unavailable");
    assert_eq!(
        codes(&answer),
        [("user".to_owned(), "dependencies-changing".to_owned())]
    );
    assert_eq!(
        answer["diagnostics"][0]["recoveryChoices"],
        json!(["retry"])
    );
    let answer = f
        .service
        .unavailable_dependencies(&project, "conversation-defaults", "/x");
    assert_eq!(answer["diagnostics"][0]["scopeId"], "p");
    assert_eq!(
        answer["diagnostics"][0]["document"],
        "conversation-defaults"
    );
    // An unrelated broken document never shows; a broken user file does.
    crate::agent::testing::put(&f.user_agent(), &json!("invalid JSON"));
    f.service.ensure_loaded(&Target::User).await.unwrap();
    let answer = f.service.unavailable_dependencies(&project, "agent", "/x");
    assert!(codes(&answer).iter().all(|(scope, _)| scope == "user"));
    assert!(!codes(&answer).is_empty());
}

#[tokio::test]
async fn a_project_document_says_whether_its_bytes_are_trusted() {
    let f = crate::agent::testing::fixture().await;
    let project = Target::Project("p".into());
    let path = f.project_agent();
    crate::agent::testing::put(
        &path,
        &json!({"version": 2, "schemaVersion": 1, "revision": 1, "overrides": {}}),
    );
    let untrusted = f.service.get_scope(&project).await.unwrap();
    assert_eq!(untrusted["trustState"], "needs_review");
    let digest = untrusted["source"]["digest"].as_str().unwrap();
    let decision = crate::schema::decode(&json!({
        "kind": "capabilities", "projectId": "p",
        "resourceKey": path.to_string_lossy(), "name": null, "status": "trusted",
        "contentDigest": crate::trust::to_trusted_digest(digest),
    }))
    .unwrap();
    f.service
        .files()
        .trust
        .decide(decision, None)
        .await
        .unwrap();
    let trusted = f.service.get_scope(&project).await.unwrap();
    assert_eq!(trusted["trustState"], "trusted");
    let user = f.service.get_scope(&Target::User).await.unwrap();
    assert_eq!(user.get("trustState"), None);
}

#[tokio::test]
async fn profiles_are_edited_as_complete_copies_and_only_the_local_shadow_is_deleted() {
    let f = crate::agent::testing::fixture().await;
    let service = &f.service;
    let (user, project) = (Target::User, Target::Project("p".into()));
    let definition = |instructions: &str| {
        json!({"schemaVersion": 1, "name": "coding", "whenToUse": "Coding",
            "usableBy": "both", "instructions": instructions})
    };
    let read = async |scope: &Target| service.read_profile(scope, "coding", false).await.unwrap();
    let save = async |scope: &Target, digest: &str, instructions: &str| {
        service
            .save_profile(scope, "coding", digest, definition(instructions))
            .await
            .unwrap()
    };
    let initial = read(&user).await;
    assert_eq!(initial["profile"]["source"], "builtin", "{initial}");
    assert_eq!(initial["localDigest"], "missing");
    let user_copy = save(&user, "missing", "User instructions").await;
    assert_eq!(user_copy["status"], "saved");
    let inherited = read(&project).await;
    assert_eq!(inherited["profile"]["source"], "user");
    assert_eq!(inherited["profile"]["local"], false);
    assert_eq!(inherited["localDigest"], "missing");
    let copy = save(&project, "missing", "Project instructions").await;
    let local = read(&project).await;
    assert_eq!(local["profile"]["source"], "project");
    assert_eq!(local["profile"]["local"], true);
    let stale = save(&project, "missing", "Again").await;
    assert_eq!(stale["status"], "conflict");
    let user_digest = user_copy["digest"].as_str().unwrap();
    let refused = service
        .delete_profile(&project, "coding", user_digest)
        .await
        .unwrap();
    assert_eq!(refused["status"], "conflict");
    let digest = copy["digest"].as_str().unwrap();
    let deleted = service
        .delete_profile(&project, "coding", digest)
        .await
        .unwrap();
    assert_eq!(deleted["status"], "saved");
    let revealed = read(&project).await;
    assert_eq!(revealed["profile"]["source"], "user");
    assert_eq!(
        revealed["profile"]["definition"]["instructions"],
        "User instructions"
    );
}

#[tokio::test]
async fn a_conflict_reloads_the_scope_and_ordinary_reads_do_not_poll() {
    let f = crate::agent::testing::fixture().await;
    let project = Target::Project("p".into());
    let status = async || f.service.get_scope(&project).await.unwrap()["status"].clone();
    assert_eq!(status().await, "available");
    crate::agent::testing::put(&f.project_agent(), &json!("broken"));
    assert_eq!(status().await, "available");
    let mutation = json!({"expectedRevision": 0, "expectedDigest": "missing",
        "changes": {}, "resets": []});
    let saved = f.service.save_scope(&project, &mutation).await.unwrap();
    assert_eq!(saved["status"], "conflict", "{saved}");
    assert_eq!(status().await, "unavailable");
    let path = f.project_agent();
    assert!(
        f.service
            .health()
            .iter()
            .any(|issue| issue["path"] == path.to_string_lossy().as_ref())
    );
    crate::agent::testing::put(
        &path,
        &json!({"version": 2, "schemaVersion": 1, "revision": 0, "overrides": {}}),
    );
    f.service.reload(&project, false, None).await.unwrap();
    assert_eq!(status().await, "available");
}
