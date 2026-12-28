use nerve_compat::path::RealPath as _;
use std::sync::Arc;

use nerve_contracts::TrustState;
use nerve_storage::db::Db;

use super::*;
use crate::trust::bytes_digest;

struct Named;

impl ProjectType for Named {
    fn id(&self) -> &str {
        "named"
    }
    fn label(&self) -> &str {
        "Named settings"
    }
    fn reset_description(&self) -> &str {
        "Removes the file."
    }
    fn path(&self) -> &str {
        "config/named.json"
    }
    fn current_version(&self) -> u64 {
        2
    }
    fn version(&self) -> (&str, u64) {
        ("version", 1)
    }
    fn trust_kind(&self) -> Option<TrustedResourceKind> {
        Some(TrustedResourceKind::Capabilities)
    }
    fn migrate(&self, _: u64, mut value: Value) -> std::result::Result<Value, Unusable> {
        value["version"] = 2.into();
        Ok(value)
    }
    fn validate(&self, value: &Value) -> std::result::Result<Value, Unusable> {
        match value["name"].is_string() {
            true => Ok(value.clone()),
            false => Err(Unusable("name: Required".to_owned())),
        }
    }
    fn fallback(&self) -> Value {
        Value::Null
    }
    fn reset(&self) -> Option<Value> {
        None
    }
    fn legacy_files(&self) -> Vec<String> {
        vec!["old-*.json".to_owned()]
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    project: Project,
    service: ProjectMigration,
    trust: TrustStore,
    file: PathBuf,
}

async fn fixture(text: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().realpath().unwrap();
    let db = Db::open(root.join("core.sqlite"), Arc::new(|_| {})).unwrap();
    db.call(|session| {
        session.conn().execute(
            "INSERT INTO project (id, name, directory, created_at, updated_at) VALUES ('p', 'p', '/p', 'x', 'x')",
            [],
        )?;
        Ok::<_, ConfigError>(())
    })
    .await
    .unwrap();
    let trust = TrustStore::load(db).await.unwrap();
    let file = root.join("project/.nerve/config/named.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    Fixture {
        project: Project {
            id: "p".into(),
            directory: root.join("project"),
        },
        service: ProjectMigration::new(root.join("home"), Some(trust.clone())),
        trust,
        file,
        _dir: dir,
    }
}

#[tokio::test]
async fn upgrades_back_up_the_original_and_carry_trust() {
    let original = "{\"name\":\"a\"}";
    let f = fixture(original).await;
    let key = f.file.to_string_lossy().into_owned();
    let kind = TrustedResourceKind::Capabilities;
    let decision = crate::schema::decode(&json!({
        "kind": "capabilities", "projectId": "p", "resourceKey": key, "name": null,
        "contentDigest": bytes_digest(original.as_bytes()), "status": "trusted",
    }))
    .unwrap();
    f.trust.decide(decision, None).await.unwrap();
    let loaded = f.service.load(&f.project, &Named).await;
    assert_eq!(loaded.classification, Classification::Migrated);
    let written = std::fs::read(&f.file).unwrap();
    assert_eq!(written, b"{\n  \"name\": \"a\",\n  \"version\": 2\n}\n");
    assert_eq!(
        f.trust
            .state(kind, Some("p"), &key, &bytes_digest(&written)),
        TrustState::Trusted
    );
    let health = f.service.health("p");
    assert_eq!(health["issues"][0]["classification"], "migrated");
    // The notice survives later healthy loads until reload.
    f.service.load(&f.project, &Named).await;
    assert_eq!(f.service.health("p"), health);
    f.service.reload(&f.project, &Named).await;
    assert_eq!(f.service.health("p")["issues"], json!([]));
}

#[tokio::test]
async fn bad_files_are_left_untouched_and_never_written() {
    let f = fixture("{\"version\":9}").await;
    let loaded = f.service.load(&f.project, &Named).await;
    assert_eq!(loaded.classification, Classification::Incompatible);
    let error = f
        .service
        .transact(
            &f.project,
            &Named,
            |_| Box::pin(async { Ok(((), Mutation::Remove)) }),
            true,
        )
        .await
        .unwrap_err();
    assert!(
        error
            .to_string()
            .ends_with("or upgrade Nerve; saving cannot overwrite the original.")
    );
    assert!(
        f.service
            .reset(&f.project, &Named, true, None)
            .await
            .is_err()
    );
    std::fs::write(&f.file, "{\"version\":2}").unwrap();
    assert_eq!(
        f.service.load(&f.project, &Named).await.classification,
        Classification::Corrupted
    );
    let reset = f
        .service
        .reset(&f.project, &Named, true, None)
        .await
        .unwrap();
    assert_eq!(reset.classification, Classification::Healthy);
    assert!(!f.file.exists());
}

#[tokio::test]
async fn a_held_lock_is_never_stolen() {
    let f = fixture("{\"name\":\"a\"}").await;
    let mut lock = f.file.as_os_str().to_owned();
    lock.push(".lock");
    std::fs::write(&lock, "").unwrap();
    let loaded = f.service.load(&f.project, &Named).await;
    assert_eq!(loaded.classification, Classification::Corrupted);
    assert!(Path::new(&lock).exists());
    assert_eq!(std::fs::read(&f.file).unwrap(), b"{\"name\":\"a\"}");
}

#[cfg(unix)]
#[tokio::test]
async fn legacy_files_are_listed_and_removed_without_following_links() {
    let f = fixture("{\"name\":\"a\",\"version\":2}").await;
    let old = f.project.directory.join(".nerve/old-a.json");
    std::fs::write(&old, "secret").unwrap();
    f.service.register(Arc::new(Named));
    f.service.load(&f.project, &Named).await;
    assert_eq!(
        f.service.health("p")["issues"][0]["classification"],
        "legacy"
    );
    let link = f.project.directory.join(".nerve/old-b.json");
    std::os::unix::fs::symlink(&f.file, &link).unwrap();
    let request = f
        .service
        .resolve(&f.project, "legacy-files", "remove-legacy", true);
    assert!(request.await.is_err());
    assert!(old.exists());
    std::fs::remove_file(&link).unwrap();
    f.service
        .resolve(&f.project, "legacy-files", "remove-legacy", true)
        .await
        .unwrap();
    assert!(!old.exists());
    assert_eq!(f.service.health("p")["issues"], json!([]));
}

#[cfg(unix)]
#[tokio::test]
async fn legacy_files_of_a_linked_project_directory_can_be_removed() {
    let mut f = fixture("{\"name\":\"a\",\"version\":2}").await;
    let old = f.project.directory.join(".nerve/old-a.json");
    std::fs::write(&old, "secret").unwrap();
    let link = f.project.directory.with_file_name("link");
    std::os::unix::fs::symlink(&f.project.directory, &link).unwrap();
    f.project.directory = link;
    f.service.register(Arc::new(Named));
    f.service.load(&f.project, &Named).await;
    f.service
        .resolve(&f.project, "legacy-files", "remove-legacy", true)
        .await
        .unwrap();
    assert!(!old.exists());
}

/// [`Named`] whose conversion fails, or is overtaken by a hand edit of `.0`.
struct Hooked(Option<PathBuf>);

impl ProjectType for Hooked {
    fn id(&self) -> &str {
        Named.id()
    }
    fn label(&self) -> &str {
        "Named settings"
    }
    fn reset_description(&self) -> &str {
        "Removes the file."
    }
    fn path(&self) -> &str {
        "config/named.json"
    }
    fn current_version(&self) -> u64 {
        2
    }
    fn version(&self) -> (&str, u64) {
        ("version", 1)
    }
    fn trust_kind(&self) -> Option<TrustedResourceKind> {
        Some(TrustedResourceKind::Capabilities)
    }
    fn migrate(&self, from: u64, value: Value) -> std::result::Result<Value, Unusable> {
        let Some(file) = &self.0 else {
            return Err(Unusable("no conversion".to_owned()));
        };
        std::fs::write(file, "{\"version\":2,\"name\":\"manual edit\"}").unwrap();
        Named.migrate(from, value)
    }
    fn validate(&self, value: &Value) -> std::result::Result<Value, Unusable> {
        Named.validate(value)
    }
    fn fallback(&self) -> Value {
        Value::Null
    }
    fn reset(&self) -> Option<Value> {
        None
    }
    fn legacy_files(&self) -> Vec<String> {
        Named.legacy_files()
    }
}

fn key(f: &Fixture) -> String {
    f.file.to_string_lossy().into_owned()
}

fn state(f: &Fixture, bytes: &[u8]) -> TrustState {
    let kind = TrustedResourceKind::Capabilities;
    f.trust
        .state(kind, Some("p"), &key(f), &bytes_digest(bytes))
}

#[tokio::test]
async fn a_failed_conversion_keeps_the_original() {
    let original = "{\"version\":1,\"name\":\"ok\"}";
    let f = fixture(original).await;
    let loaded = f.service.load(&f.project, &Hooked(None)).await;
    assert_eq!(loaded.classification, Classification::Corrupted);
    assert_eq!(std::fs::read_to_string(&f.file).unwrap(), original);
    let issue = f.service.health("p")["issues"][0].clone();
    assert!(Path::new(issue["path"].as_str().unwrap()).is_absolute());
}

#[tokio::test]
async fn a_concurrent_edit_abandons_the_conversion_and_reads_the_new_bytes() {
    let f = fixture("{\"version\":1,\"name\":\"old\"}").await;
    let kind = Hooked(Some(f.file.clone()));
    let loaded = f.service.load(&f.project, &kind).await;
    let written = std::fs::read_to_string(&f.file).unwrap();
    assert_eq!(written, "{\"version\":2,\"name\":\"manual edit\"}");
    assert!(loaded.classification.usable());
}

#[cfg(unix)]
#[tokio::test]
async fn a_failed_write_leaves_the_original() {
    use std::os::unix::fs::PermissionsExt;
    let original = "{\"name\":\"a\"}";
    let f = fixture(original).await;
    let directory = f.file.parent().unwrap();
    let mode = |mode| std::fs::set_permissions(directory, std::fs::Permissions::from_mode(mode));
    mode(0o500).unwrap();
    let loaded = f.service.load(&f.project, &Named).await;
    mode(0o700).unwrap();
    assert!(!loaded.classification.usable());
    assert_eq!(std::fs::read_to_string(&f.file).unwrap(), original);
}

#[tokio::test]
async fn reload_and_the_resolve_actions_clear_fixed_issues_without_granting_trust() {
    let f = fixture("broken").await;
    f.service.register(Arc::new(Named));
    f.service.load(&f.project, &Named).await;
    let fixed = "{\"version\":2,\"name\":\"fixed\"}";
    std::fs::write(&f.file, fixed).unwrap();
    f.service.reload(&f.project, &Named).await;
    assert_eq!(f.service.health("p")["issues"], json!([]));
    assert_eq!(state(&f, fixed.as_bytes()), TrustState::NeedsReview);

    std::fs::write(&f.file, "broken").unwrap();
    f.service.load(&f.project, &Named).await;
    let unconfirmed = f.service.resolve(&f.project, "named", "reset", false);
    assert!(unconfirmed.await.is_err());
    assert!(f.file.exists());
    f.service
        .resolve(&f.project, "named", "reset", true)
        .await
        .unwrap();
    assert!(!f.file.exists());
    assert_eq!(f.service.health("p")["issues"], json!([]));
    assert!(
        f.trust
            .find(TrustedResourceKind::Capabilities, Some("p"), &key(&f))
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn feature_writes_keep_trusted_and_new_files_trusted() {
    let f = fixture("{\"version\":2,\"name\":\"a\"}").await;
    std::fs::remove_file(&f.file).unwrap();
    let write = |name: &'static str| {
        f.service.transact(
            &f.project,
            &Named,
            move |_| {
                Box::pin(async move {
                    let document = json!({"version": 2, "name": name});
                    Ok(((), Mutation::Write(document)))
                })
            },
            true,
        )
    };
    write("new").await.unwrap();
    assert_eq!(
        state(&f, &std::fs::read(&f.file).unwrap()),
        TrustState::Trusted
    );
    write("next").await.unwrap();
    assert_eq!(
        state(&f, &std::fs::read(&f.file).unwrap()),
        TrustState::Trusted
    );
    std::fs::write(&f.file, "{\"version\":2,\"name\":\"hand\"}").unwrap();
    write("after").await.unwrap();
    assert_eq!(
        state(&f, &std::fs::read(&f.file).unwrap()),
        TrustState::NeedsReview
    );
}

#[tokio::test]
async fn removing_legacy_files_never_resets_a_corrupt_current_file() {
    let f = fixture("broken current").await;
    let old = f.project.directory.join(".nerve/old-a.json");
    std::fs::write(&old, "broken old").unwrap();
    f.service.register(Arc::new(Named));
    let loaded = f.service.load(&f.project, &Named).await;
    assert_eq!(loaded.classification, Classification::Corrupted);
    let classes = || {
        let health = f.service.health("p");
        let issues = health["issues"].as_array().unwrap();
        let mut classes: Vec<_> = issues
            .iter()
            .map(|i| i["classification"].as_str().unwrap().to_owned())
            .collect();
        classes.sort();
        classes
    };
    assert_eq!(classes(), ["corrupted", "legacy"]);
    let reset = f.service.resolve(&f.project, "legacy-files", "reset", true);
    let refused = reset.await.unwrap_err();
    assert!(refused.to_string().contains("cannot be reset"), "{refused}");
    f.service
        .resolve(&f.project, "legacy-files", "remove-legacy", true)
        .await
        .unwrap();
    assert!(!old.exists());
    assert_eq!(std::fs::read_to_string(&f.file).unwrap(), "broken current");
    assert_eq!(classes(), ["corrupted"]);
}

#[cfg(unix)]
#[tokio::test]
async fn legacy_removal_never_follows_a_folder_link() {
    let f = fixture("{\"version\":2,\"name\":\"a\"}").await;
    let nerve = f.project.directory.join(".nerve");
    std::fs::create_dir_all(nerve.join("suggestions")).unwrap();
    let active = nerve.join("suggestions/current.md");
    std::fs::write(&active, "Active suggestion").unwrap();
    std::os::unix::fs::symlink(nerve.join("suggestions"), nerve.join("subagents")).unwrap();
    f.service.register(Arc::new(Named));
    f.service
        .register(crate::project::types::subagent_catalog());
    f.service.load(&f.project, &Named).await;
    let request = f
        .service
        .resolve(&f.project, "legacy-files", "remove-legacy", true);
    let refused = request.await.unwrap_err();
    assert!(
        refused.to_string().contains("Remove legacy links manually"),
        "{refused}"
    );
    assert_eq!(
        std::fs::read_to_string(&active).unwrap(),
        "Active suggestion"
    );
    assert_eq!(
        f.service.health("p")["issues"][0]["classification"],
        "legacy"
    );
}

#[tokio::test]
async fn a_failed_quarantine_preserves_every_old_file_and_the_notice() {
    let f = fixture("{\"version\":2,\"name\":\"a\"}").await;
    let old = f.project.directory.join(".nerve/old-a.json");
    std::fs::write(&old, "original bytes").unwrap();
    f.service.register(Arc::new(Named));
    f.service.load(&f.project, &Named).await;
    // A file where the quarantine folder belongs.
    let home = f.file.ancestors().nth(4).unwrap().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("quarantine"), "blocked").unwrap();
    let removal = f
        .service
        .resolve(&f.project, "legacy-files", "remove-legacy", true);
    assert!(removal.await.is_err());
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "original bytes");
    assert_eq!(
        f.service.health("p")["issues"][0]["classification"],
        "legacy"
    );
}

fn put(f: &Fixture, path: &str, text: &str) -> PathBuf {
    let path = path
        .split('/')
        .fold(f.project.directory.join(".nerve"), |at, part| at.join(part));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path
}

fn moved_keys() -> Value {
    json!({
        "jira": {"enabled": true, "profileId": "acme"},
        "generate_image": {"enabled": true, "settings": {"provider": "openai-codex"}},
        "explain_image": {"enabled": true, "settings": {"thinkingLevel": "off"}},
        "quick_script": {"enabled": true, "settings": {"diagram": {"url": "https://k/"}}},
        "python_exec": {"enabled": true}
    })
}

#[tokio::test]
async fn every_type_handles_healthy_newer_broken_and_reset_and_migrates_older_bytes() {
    let preferences = json!({"schemaVersion": 1, "revision": 0, "overrides": {}});
    let profile = json!({
        "schemaVersion": 1, "name": "review", "usableBy": "subagent",
        "instructions": "Review carefully"
    });
    let with = |base: &Value, key: &str, value: Value| {
        let mut next = base.clone();
        next[key] = value;
        next
    };
    let older_agent = with(&preferences, "overrides", json!({"tools": moved_keys()}));
    let cases = [
        (
            types::agent_settings(),
            with(&preferences, "version", json!(2)),
            Some(older_agent),
        ),
        (
            types::extensions(),
            json!({"schemaVersion": 1, "revision": 0, "extensions": {}}),
            None,
        ),
        (types::conversation_defaults(), preferences.clone(), None),
        (
            types::capabilities(),
            json!({"schemaVersion": 4, "overrides": {"tools": {"web_search": {"enabled": false}}}}),
            Some(json!({"schemaVersion": 2, "tools": {"web_search": {"enabled": false}}})),
        ),
        (
            types::subagent_catalog(),
            json!({"version": 2, "schemaVersion": 1, "profiles": {}}),
            Some(json!({"enabled": {"review": false}})),
        ),
        (
            types::profile("review").unwrap(),
            with(
                &with(&profile, "whenToUse", json!("Review")),
                "version",
                json!(3),
            ),
            Some(with(&profile, "description", json!("Review"))),
        ),
        (
            types::permissions(),
            json!({"schemaVersion": 2, "version": 4, "overlays": []}),
            Some(json!({"schemaVersion": 2, "overlays": []})),
        ),
    ];
    for (kind, healthy, older) in cases {
        let id = kind.id().to_owned();
        let f = fixture("{}").await;
        f.service.register(kind.clone());
        let file = put(&f, kind.path(), &healthy.to_string());
        let loaded = f.service.load(&f.project, kind.as_ref()).await;
        assert_eq!(loaded.classification, Classification::Healthy, "{id}");

        let newer = with(
            &healthy,
            kind.version().0,
            json!(kind.current_version() + 1),
        );
        put(&f, kind.path(), &newer.to_string());
        let loaded = f.service.load(&f.project, kind.as_ref()).await;
        assert_eq!(loaded.classification, Classification::Incompatible, "{id}");
        let refused = f.service.reset(&f.project, kind.as_ref(), true, None).await;
        let refused = refused.unwrap_err().to_string();
        assert!(refused.contains("Only corrupted"), "{id}: {refused}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), newer.to_string());

        put(&f, kind.path(), "broken JSON");
        let loaded = f.service.load(&f.project, kind.as_ref()).await;
        assert_eq!(loaded.classification, Classification::Corrupted, "{id}");
        let called = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = called.clone();
        let refused = f
            .service
            .transact(
                &f.project,
                kind.as_ref(),
                move |_| {
                    seen.store(true, std::sync::atomic::Ordering::SeqCst);
                    Box::pin(async { Ok(((), Mutation::Keep)) })
                },
                false,
            )
            .await;
        assert!(refused.is_err(), "{id}");
        assert!(!called.load(std::sync::atomic::Ordering::SeqCst), "{id}");
        let refused = f
            .service
            .reset(&f.project, kind.as_ref(), false, None)
            .await;
        let refused = refused.unwrap_err().to_string();
        assert!(refused.contains("confirmation"), "{id}: {refused}");
        let reset = f
            .service
            .reset(&f.project, kind.as_ref(), true, None)
            .await
            .unwrap();
        assert_eq!(reset.classification, Classification::Healthy, "{id}");
        assert!(!file.exists(), "{id}");
        let quarantined = f
            .file
            .ancestors()
            .nth(4)
            .unwrap()
            .join("home/quarantine/project-configuration");
        assert!(std::fs::read_dir(quarantined).unwrap().next().is_some());

        let Some(older) = older else { continue };
        let f = fixture("{}").await;
        let file = put(&f, kind.path(), &older.to_string());
        let loaded = f.service.load(&f.project, kind.as_ref()).await;
        assert_eq!(loaded.classification, Classification::Migrated, "{id}");
        assert_ne!(std::fs::read_to_string(&file).unwrap(), older.to_string());
        let again = f.service.load(&f.project, kind.as_ref()).await;
        assert_eq!(again.classification, Classification::Healthy, "{id}");
    }
}

#[tokio::test]
async fn harness_and_markdown_are_notices_and_catalog_entries_create_no_profiles() {
    let f = fixture("{}").await;
    let harness = put(&f, "config/harness.json", "not even JSON");
    let markdown = put(&f, "subagents/review.md", "old Markdown");
    put(
        &f,
        "config/subagents.json",
        &json!({"schemaVersion": 1, "profiles": {
            "review": {"description": "Old review", "instructions": "Do work"}
        }})
        .to_string(),
    );
    for (kind, expected) in [
        (types::agent_settings(), Classification::Healthy),
        (types::conversation_defaults(), Classification::Healthy),
        (types::subagent_catalog(), Classification::Migrated),
    ] {
        f.service.register(kind.clone());
        let loaded = f.service.load(&f.project, kind.as_ref()).await;
        assert_eq!(loaded.classification, expected, "{}", kind.id());
    }
    let profile = types::profile("review").unwrap();
    let loaded = f.service.load(&f.project, profile.as_ref()).await;
    assert_eq!(loaded.value, Value::Null);
    for name in [
        "config/agent.json",
        "config/conversation-defaults.json",
        "agent-profiles/review.json",
    ] {
        assert!(!f.project.directory.join(".nerve").join(name).exists());
    }
    assert_eq!(std::fs::read_to_string(&harness).unwrap(), "not even JSON");
    assert_eq!(std::fs::read_to_string(&markdown).unwrap(), "old Markdown");
    let health = f.service.health("p");
    let legacy = health["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|issue| issue["classification"] == "legacy")
        .unwrap();
    assert_eq!(
        legacy["files"],
        json!([harness.to_string_lossy(), markdown.to_string_lossy()])
    );
}

#[tokio::test]
async fn keys_that_moved_to_extensions_are_dropped_with_a_notice() {
    let f = fixture("{}").await;
    let preferences = json!({"schemaVersion": 1, "revision": 0, "overrides": {}});
    let mut old = preferences.clone();
    old["overrides"] = json!({"tools": moved_keys()});
    let agent = put(&f, "config/agent.json", &old.to_string());
    let kind = types::agent_settings();
    f.service.register(kind.clone());
    let read = |path: &PathBuf| -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    };
    let notice = |f: &Fixture| -> String {
        f.service.health("p")["issues"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|issue| issue["type"] == "agent-settings")
            .filter_map(|issue| issue["message"].as_str())
            .collect()
    };
    let loaded = f.service.load(&f.project, kind.as_ref()).await;
    assert_eq!(loaded.classification, Classification::Migrated);
    let mut upgraded = preferences.clone();
    upgraded["overrides"] = json!({"tools": {
        "quick_script": {"enabled": true}, "python_exec": {"enabled": true}
    }});
    upgraded["version"] = json!(2);
    assert_eq!(read(&agent), upgraded);
    assert!(notice(&f).contains("moved to Extensions"));
    assert!(notice(&f).contains("Jira, Confluence"));

    let capabilities = put(
        &f,
        "config/capabilities.json",
        &json!({"schemaVersion": 3, "overrides": {
            "tools": {"web_search": {"enabled": true, "profileId": "tav"}}
        }})
        .to_string(),
    );
    let kind_of_capabilities = types::capabilities();
    f.service.register(kind_of_capabilities.clone());
    f.service
        .load(&f.project, kind_of_capabilities.as_ref())
        .await;
    assert_eq!(
        read(&capabilities),
        json!({"schemaVersion": 4, "overrides": {"tools": {"web_search": {"enabled": true}}}})
    );
    // Nothing moved: no notice beyond the plain upgrade.
    put(&f, "config/agent.json", &preferences.to_string());
    f.service
        .resolve(&f.project, "agent-settings", "reload", false)
        .await
        .unwrap();
    assert!(!notice(&f).contains("moved to Extensions"));
}

#[tokio::test]
async fn files_with_half_a_surrogate_pair_are_read_and_not_rewritten() {
    use crate::home::{HomeDocument, HomeSettings};
    let half = r#""a\ud800""#;
    // A project file of the current version and one a read would otherwise upgrade.
    for (case, text) in [
        ("current", format!("{{\"name\":{half},\"version\":2}}")),
        ("older", format!("{{\"name\":{half}}}")),
    ] {
        let f = fixture(&text).await;
        let loaded = f.service.load(&f.project, &Named).await;
        assert_eq!(loaded.value["name"], "a\u{fffd}", "{case}");
        assert_eq!(
            loaded.source_digest,
            Some(digest_bytes(text.as_bytes())),
            "{case}"
        );
        assert_eq!(f.service.health("p")["issues"], json!([]), "{case}");
        assert_eq!(std::fs::read_to_string(&f.file).unwrap(), text, "{case}");
    }
    // A home document: read without a write; a save changes only that character.
    let dir = tempfile::tempdir().unwrap();
    let home = HomeSettings::new(nerve_storage::paths::HomePaths::new(dir.path()));
    home.load(true).await.unwrap();
    let ui = home.path(HomeDocument::Ui).to_path_buf();
    let good = std::fs::read_to_string(&ui).unwrap();
    let text = good.replace(
        "\"vocabulary\": []",
        &format!("\"vocabulary\": [\n      {half}\n    ]"),
    );
    assert_ne!(text, good);
    std::fs::write(&ui, &text).unwrap();
    let documents = home.load(false).await.unwrap();
    assert!(home.health().await.is_empty());
    assert_eq!(std::fs::read_to_string(&ui).unwrap(), text);
    let mut settings = serde_json::to_value(documents.settings().unwrap()).unwrap();
    settings["ui"]["zoomLevel"] = 2.into();
    home.save_settings(crate::schema::decode(&settings).unwrap())
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&ui).unwrap(),
        text.replace("\\ud800", "\u{fffd}")
            .replace("\"zoomLevel\": 0", "\"zoomLevel\": 2")
    );
}
