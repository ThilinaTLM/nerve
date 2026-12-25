use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use super::*;

#[derive(Default, Clone)]
struct Test {
    path: PathBuf,
    required: bool,
    publish_fails: Arc<AtomicBool>,
    blocked: Arc<AtomicBool>,
}

#[async_trait]
impl Documents for Test {
    type Scope = ();
    fn path(&self, (): &()) -> Result<PathBuf> {
        Ok(self.path.clone())
    }
    fn required(&self, (): &()) -> bool {
        self.required
    }
    async fn before_load(&self, (): &()) -> Vec<DocumentIssue> {
        if self.blocked.load(Ordering::SeqCst) {
            vec![DocumentIssue::new("legacy-conversion-required", "")]
        } else {
            Vec::new()
        }
    }
    fn publish(&self, (): &(), _: &Loaded) -> Result<()> {
        if self.publish_fails.load(Ordering::SeqCst) {
            Err(ConfigError::msg("subscriber failed"))
        } else {
            Ok(())
        }
    }
    fn empty(&self, (): &()) -> Value {
        json!({"schemaVersion": 1, "revision": 0, "name": ""})
    }
    fn parse(&self, input: &Value, (): &()) -> std::result::Result<Value, Vec<DocumentIssue>> {
        if input["name"].is_string() {
            Ok(input.clone())
        } else {
            Err(vec![DocumentIssue::new("invalid-value", "/name")])
        }
    }
    fn supported_version(&self) -> u64 {
        1
    }
}

fn rename(name: &str) -> Change {
    let name = name.to_owned();
    Box::new(move |mut document| {
        Box::pin(async move {
            document["name"] = name.into();
            Ok(document)
        })
    })
}

#[tokio::test]
async fn saves_check_the_revision_and_external_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config").join("doc.json");
    let store = ScopedStore::new(Test {
        path: path.clone(),
        ..Default::default()
    });
    let health = store.ensure_loaded(&()).await.unwrap();
    assert_eq!(health.status(), "missing-optional");
    assert!(!path.exists());
    let fence = store.fence(&[()], false).unwrap();
    let expected = Expected {
        revision: 0,
        digest: MISSING.into(),
    };
    let saved = store.save(&(), expected, rename("a")).await.unwrap();
    assert!(!fence.is_current());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{\n  \"schemaVersion\": 1,\n  \"revision\": 1,\n  \"name\": \"a\"\n}\n"
    );
    let expected = Expected {
        revision: 1,
        digest: saved.value.digest.clone(),
    };
    std::fs::write(
        &path,
        "{\"schemaVersion\":1,\"revision\":1,\"name\":\"edited\"}",
    )
    .unwrap();
    let conflict = store.save(&(), expected, rename("b")).await.unwrap_err();
    assert_eq!(conflict, ConfigError::Conflict);
    // The conflict reloaded the scope.
    let loaded = store.peek(&()).unwrap();
    assert_eq!(loaded.loaded().unwrap().document["name"], "edited");
}

#[tokio::test]
async fn an_invalid_file_never_replaces_a_loaded_one_and_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("doc.json");
    let store = ScopedStore::new(Test {
        path: path.clone(),
        ..Default::default()
    });
    std::fs::write(&path, "{\"name\":\"good\"}").unwrap();
    store.ensure_loaded(&()).await.unwrap();
    std::fs::write(&path, "{broken").unwrap();
    let kept = store.reload_keeping_loaded(&(), None).await.unwrap();
    assert_eq!(kept.rejected[0].code, "malformed-json");
    assert_eq!(kept.health.status(), "ready");
    let health = store.reload(&()).await.unwrap();
    assert_eq!(health.status(), "unavailable");
    let expected = Expected {
        revision: 0,
        digest: MISSING.into(),
    };
    let error = store.save(&(), expected, rename("x")).await.unwrap_err();
    assert_eq!(error, ConfigError::Unavailable);
    std::fs::write(&path, "{\"schemaVersion\":2,\"name\":\"new\"}").unwrap();
    let health = store.reload(&()).await.unwrap();
    assert_eq!(health.issues()[0].code, "future-version");
}

#[tokio::test]
async fn creation_starts_at_revision_one_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.json");
    let store = ScopedStore::new(Test {
        path: path.clone(),
        ..Default::default()
    });
    let document = |revision: u64| json!({"schemaVersion": 1, "revision": revision, "name": "a"});
    let error = store.create(&(), document(0)).await.unwrap_err();
    assert!(error.to_string().contains("revision one"), "{error}");
    assert!(!path.exists());
    let first = store.create(&(), document(1)).await.unwrap();
    assert_eq!(first.value.revision, 1);
    let again = store.create(&(), document(1)).await.unwrap_err();
    assert_eq!(again, ConfigError::Conflict);
}

fn at(path: &std::path::Path) -> Test {
    Test {
        path: path.to_path_buf(),
        ..Default::default()
    }
}

fn missing(revision: u64) -> Expected {
    Expected {
        revision,
        digest: MISSING.into(),
    }
}

#[tokio::test]
async fn startup_is_lazy_and_only_a_required_document_must_exist() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("doc.json");
    let optional = ScopedStore::new(at(&path));
    assert!(optional.peek(&()).is_none());
    let health = optional.ensure_loaded(&()).await.unwrap();
    assert_eq!(health.status(), "missing-optional");
    assert!(!path.exists());
    let required = ScopedStore::new(Test {
        required: true,
        ..at(&path)
    });
    let health = required.ensure_loaded(&()).await.unwrap();
    assert_eq!(health.issues()[0].code, "missing-required");
    assert!(!path.exists());
}

#[tokio::test]
async fn revision_and_digest_are_both_required_across_stores() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("doc.json");
    let (first, second) = (ScopedStore::new(at(&path)), ScopedStore::new(at(&path)));
    second.ensure_loaded(&()).await.unwrap();
    let saved = first.save(&(), missing(0), rename("a")).await.unwrap();
    let digest = saved.value.digest.clone();
    for stale in [
        missing(1),
        Expected {
            revision: 0,
            digest: digest.clone(),
        },
    ] {
        let error = first.save(&(), stale, rename("b")).await.unwrap_err();
        assert_eq!(error, ConfigError::Conflict);
    }
    let error = second.save(&(), missing(0), rename("c")).await.unwrap_err();
    assert_eq!(error, ConfigError::Conflict);
}

#[tokio::test]
async fn of_concurrent_saves_from_one_baseline_only_one_commits() {
    let dir = tempfile::tempdir().unwrap();
    let store = ScopedStore::new(at(&dir.path().join("doc.json")));
    let (a, b) = tokio::join!(
        store.save(&(), missing(0), rename("a")),
        store.save(&(), missing(0), rename("b")),
    );
    assert_eq!(a.unwrap().value.revision, 1);
    assert_eq!(b.unwrap_err(), ConfigError::Conflict);
}

#[tokio::test]
async fn an_invalid_candidate_keeps_the_old_version_and_releases_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    let store = ScopedStore::new(at(&dir.path().join("doc.json")));
    let bad: Change = Box::new(|mut document| {
        Box::pin(async move {
            document["name"] = 3.into();
            Ok(document)
        })
    });
    assert!(store.save(&(), missing(0), bad).await.is_err());
    let health = store.peek(&()).unwrap();
    assert_eq!(health.loaded().unwrap().revision, 0);
    store.save(&(), missing(0), rename("a")).await.unwrap();
}

#[tokio::test]
async fn a_failed_publication_blocks_until_reload() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("doc.json");
    let documents = at(&path);
    let fails = documents.publish_fails.clone();
    let store = ScopedStore::new(documents);
    store.ensure_loaded(&()).await.unwrap();
    fails.store(true, Ordering::SeqCst);
    assert!(store.save(&(), missing(0), rename("a")).await.is_err());
    assert_eq!(store.peek(&()).unwrap().status(), "unavailable");
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("\"revision\": 1")
    );
    let error = store.save(&(), missing(1), rename("b")).await.unwrap_err();
    assert_eq!(error, ConfigError::Unavailable);
    fails.store(false, Ordering::SeqCst);
    let health = store.ensure_loaded(&()).await.unwrap();
    assert_eq!(health.status(), "unavailable");
    let health = store.reload(&()).await.unwrap();
    assert_eq!(health.loaded().unwrap().revision, 1);
}

#[tokio::test]
async fn failures_are_told_apart_keep_the_bytes_and_are_cached() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("doc.json");
    let store = ScopedStore::new(at(&path));
    for (content, code) in [
        ("{", "malformed-json"),
        ("{\"schemaVersion\":9,\"name\":\"a\"}", "future-version"),
        ("{\"schemaVersion\":1,\"name\":3}", "invalid-value"),
    ] {
        std::fs::write(&path, content).unwrap();
        let health = store.reload(&()).await.unwrap();
        assert_eq!(health.issues()[0].code, code);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
    }
    std::fs::write(&path, "{\"name\":\"a\"}").unwrap();
    let health = store.ensure_loaded(&()).await.unwrap();
    assert_eq!(health.status(), "unavailable");
    let health = store.reload(&()).await.unwrap();
    assert_eq!(health.status(), "ready");
    let folder = ScopedStore::new(at(dir.path()));
    let health = folder.ensure_loaded(&()).await.unwrap();
    assert_eq!(health.issues()[0].code, "io-error");
}

#[tokio::test]
async fn a_blocked_prerequisite_revokes_work_and_clears_only_on_reload() {
    let dir = tempfile::tempdir().unwrap();
    let documents = at(&dir.path().join("doc.json"));
    let blocked = documents.blocked.clone();
    let store = ScopedStore::new(documents);
    store.ensure_loaded(&()).await.unwrap();
    let fence = store.fence(&[()], false).unwrap();
    assert!(fence.is_current());
    blocked.store(true, Ordering::SeqCst);
    let health = store.reload(&()).await.unwrap();
    assert_eq!(health.issues()[0].code, "legacy-conversion-required");
    assert!(!fence.is_current());
    let error = store.save(&(), missing(0), rename("a")).await.unwrap_err();
    assert_eq!(error, ConfigError::Unavailable);
    blocked.store(false, Ordering::SeqCst);
    let health = store.ensure_loaded(&()).await.unwrap();
    assert_eq!(health.status(), "unavailable");
    let health = store.reload(&()).await.unwrap();
    assert_eq!(health.status(), "missing-optional");
}
