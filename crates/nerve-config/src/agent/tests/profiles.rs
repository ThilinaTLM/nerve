use serde_json::{Value, json};

use super::super::testing::{Fixture, fixture};
use super::*;
use nerve_contracts::{TrustDecision, TrustedResourceStatus};

fn profile(name: &str, instructions: &str) -> Value {
    json!({"schemaVersion": 1, "name": name, "whenToUse": "Coding", "usableBy": "both",
        "instructions": instructions})
}

fn catalog(f: &Fixture) -> ProfileCatalog {
    ProfileCatalog::new(f.service.files().clone(), Arc::new(|_| {}))
}

fn file(f: &Fixture, scope: &str, name: &str) -> std::path::PathBuf {
    let directory = (scope == "project").then_some(f.project.as_path());
    let path = f.service.files().paths.profile_dir(directory);
    std::fs::create_dir_all(&path).unwrap();
    path.join(format!("{name}.json"))
}

async fn trust_project(f: &Fixture, name: &str, digest: &str) {
    let decision = TrustDecision {
        kind: TrustedResourceKind::AgentProfile,
        project_id: Some("p".into()),
        resource_key: file(f, "project", name).to_string_lossy().into_owned(),
        name: None,
        content_digest: crate::trust::to_trusted_digest(digest),
        status: TrustedResourceStatus::Trusted,
        grants: None,
    };
    f.service
        .files()
        .trust
        .decide(decision, None)
        .await
        .unwrap();
}

fn code(lookup: &Lookup) -> &str {
    match lookup {
        Lookup::Available { .. } => "available",
        Lookup::Unavailable { diagnostics } => diagnostics[0]["code"].as_str().unwrap(),
    }
}

#[tokio::test]
async fn definitions_shadow_completely_and_project_trust_binds_exact_bytes() {
    let f = fixture().await;
    let catalog = catalog(&f);
    let project = Target::Project("p".into());
    assert_eq!(
        code(&catalog.get("coding", Some("p"), false).await.unwrap()),
        "available"
    );

    let mut user = profile("coding", "User");
    user["enabled"] = false.into();
    user["recommendations"] = json!({"reasoningLevel": "low"});
    let (digest, _) = catalog
        .save(&Target::User, "coding", MISSING, user)
        .await
        .unwrap();
    let written = std::fs::read_to_string(file(&f, "user", "coding")).unwrap();
    assert!(!written.contains("revision"));
    let local = catalog
        .get("coding", Some("p"), false)
        .await
        .unwrap()
        .to_json();
    assert_eq!(local["source"], "user");
    assert_eq!(local["digest"], digest.as_str());
    assert_eq!(local["definition"]["enabled"], false);

    let (project_digest, _) = catalog
        .save(&project, "coding", MISSING, profile("coding", "Project"))
        .await
        .unwrap();
    trust_project(&f, "coding", &project_digest).await;
    let trusted = catalog
        .get("coding", Some("p"), false)
        .await
        .unwrap()
        .to_json();
    assert_eq!(trusted["source"], "project");
    assert!(trusted["definition"].get("recommendations").is_none());

    // Changed outside Nerve: the approval no longer matches, and the user's copy does not
    // take over.
    let changed = profile("coding", "Changed bytes").to_string();
    std::fs::write(file(&f, "project", "coding"), changed).unwrap();
    catalog.reload(&project, "coding").await.unwrap();
    let lookup = catalog.get("coding", Some("p"), false).await.unwrap();
    assert_eq!(code(&lookup), "needs-review");
}

#[tokio::test]
async fn a_malformed_shadow_never_falls_back_and_other_entries_stay_usable() {
    let f = fixture().await;
    let catalog = catalog(&f);
    std::fs::write(file(&f, "project", "coding"), "{").unwrap();
    let lookup = catalog.get("coding", Some("p"), false).await.unwrap();
    assert_eq!(code(&lookup), "malformed-json");

    let mut explore = profile("explore", "Explore");
    explore["usableBy"] = "subagent".into();
    explore["enabled"] = false.into();
    catalog
        .save(&Target::User, "explore", MISSING, explore)
        .await
        .unwrap();
    assert_eq!(
        code(&catalog.get("explore", Some("p"), true).await.unwrap()),
        "available"
    );
    let lead = catalog.get("explore", Some("p"), false).await.unwrap();
    assert_eq!(code(&lead), "inapplicable-profile");
    let list = catalog.list(Some("p"), true).await.unwrap();
    assert_eq!(code(&list.profiles["explore"]), "available");
    assert_ne!(code(&list.profiles["coding"]), "available");
    assert!(
        catalog
            .health()
            .iter()
            .any(|i| i["code"] == "malformed-json")
    );
}

#[tokio::test]
async fn saves_detect_external_edits_and_check_name_and_version() {
    let f = fixture().await;
    let catalog = catalog(&f);
    let user = Target::User;
    let mut revisioned = profile("coding", "User");
    revisioned["revision"] = 0.into();
    assert!(
        catalog
            .save(&user, "coding", MISSING, revisioned)
            .await
            .is_err()
    );
    let other = profile("explore", "User");
    assert!(catalog.save(&user, "coding", MISSING, other).await.is_err());

    let good = profile("coding", "User");
    let (first, _) = catalog
        .save(&user, "coding", MISSING, good.clone())
        .await
        .unwrap();
    let changed = good.to_string();
    let path = file(&f, "user", "coding");
    std::fs::write(&path, &changed).unwrap();
    let error = catalog
        .save(&user, "coding", &first, profile("coding", "Again"))
        .await
        .unwrap_err();
    assert_eq!(error, ConfigError::Conflict);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), changed);

    let mut future = good;
    future["schemaVersion"] = 2.into();
    std::fs::write(&path, future.to_string()).unwrap();
    catalog.reload(&user, "coding").await.unwrap();
    let lookup = catalog.get("coding", None, false).await.unwrap();
    assert_eq!(code(&lookup), "future-version");
    assert!(catalog.get("../escape", None, false).await.is_err());
}

#[tokio::test]
async fn editing_reports_the_shadowed_layer() {
    let f = fixture().await;
    let catalog = catalog(&f);
    let project = Target::Project("p".into());
    let shadows = async |scope: &Target, name: &str| {
        let (entry, _) = catalog.read_for_editing(scope, name, false).await.unwrap();
        entry.get("shadows").cloned()
    };
    assert_eq!(shadows(&Target::User, "coding").await, None);
    let coding = profile("coding", "Mine");
    catalog
        .save(&Target::User, "coding", MISSING, coding.clone())
        .await
        .unwrap();
    assert_eq!(
        shadows(&Target::User, "coding").await,
        Some("builtin".into())
    );
    catalog
        .save(&project, "coding", MISSING, coding)
        .await
        .unwrap();
    assert_eq!(shadows(&project, "coding").await, Some("user".into()));
    catalog
        .save(&project, "own", MISSING, profile("own", "Own"))
        .await
        .unwrap();
    assert_eq!(shadows(&project, "own").await, None);
}

#[tokio::test]
async fn a_user_profile_needs_trust_and_nerves_own_writes_keep_it() {
    let f = fixture().await;
    let catalog = catalog(&f);
    let reviewer = profile("reviewer", "Review.").to_string();
    std::fs::write(file(&f, "user", "reviewer"), reviewer).unwrap();
    let waiting = catalog.get("reviewer", None, false).await.unwrap();
    assert_eq!(code(&waiting), "needs-review");

    let user = Target::User;
    let (first, _) = catalog
        .save(&user, "writer", MISSING, profile("writer", "Write"))
        .await
        .unwrap();
    assert_eq!(
        code(&catalog.get("writer", None, false).await.unwrap()),
        "available"
    );
    let (second, _) = catalog
        .save(&user, "writer", &first, profile("writer", "Edited"))
        .await
        .unwrap();
    assert_eq!(
        code(&catalog.get("writer", None, false).await.unwrap()),
        "available"
    );
    catalog.delete(&user, "writer", &second).await.unwrap();
    let gone = catalog.get("writer", None, false).await.unwrap();
    assert_eq!(code(&gone), "missing-profile");
}

#[test]
fn every_built_in_profile_is_valid_and_keyed_by_its_name() {
    for (name, bytes) in BUILTIN_PROFILES {
        let value: serde_json::Value = serde_json::from_str(bytes).unwrap();
        let definition =
            crate::schema::normalize::<nerve_contracts::ProfileDefinition>(&value).unwrap();
        assert_eq!(definition["name"], name);
    }
}

#[tokio::test]
async fn legacy_catalog_and_markdown_names_are_never_profiles() {
    let f = fixture().await;
    let catalog = catalog(&f);
    let root = f.project.join(".nerve");
    crate::agent::testing::put(
        &root.join("config/subagents.json"),
        &json!({"schemaVersion": 1, "profiles": {
            "catalog-only": {"description": "Old profile", "instructions": "Do work"}
        }}),
    );
    crate::agent::testing::put(
        &root.join("subagents/markdown-only.md"),
        &json!("Old Markdown is not decoded"),
    );
    let listed = catalog.list(Some("p"), true).await.unwrap();
    let editing = catalog
        .list_for_editing(&Target::Project("p".into()), true)
        .await
        .unwrap();
    let text = format!("{:?}{editing}", listed.profiles.keys().collect::<Vec<_>>());
    for name in ["catalog-only", "markdown-only"] {
        assert!(!text.contains(name), "{text}");
        assert!(!root.join(format!("agent-profiles/{name}.json")).exists());
    }
}
