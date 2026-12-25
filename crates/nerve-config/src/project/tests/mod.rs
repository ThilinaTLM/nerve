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
    let root = dir.path().canonicalize().unwrap();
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
