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
