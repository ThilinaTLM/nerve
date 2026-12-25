use serde_json::{Value, json};

use super::*;

struct Test {
    path: PathBuf,
}

#[async_trait]
impl Documents for Test {
    type Scope = ();
    fn path(&self, (): &()) -> Result<PathBuf> {
        Ok(self.path.clone())
    }
    fn required(&self, (): &()) -> bool {
        false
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
    let store = ScopedStore::new(Test { path: path.clone() });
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
    let store = ScopedStore::new(Test { path: path.clone() });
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
    let store = ScopedStore::new(Test { path: path.clone() });
    let document = |revision: u64| json!({"schemaVersion": 1, "revision": revision, "name": "a"});
    let error = store.create(&(), document(0)).await.unwrap_err();
    assert!(error.to_string().contains("revision one"), "{error}");
    assert!(!path.exists());
    let first = store.create(&(), document(1)).await.unwrap();
    assert_eq!(first.value.revision, 1);
    let again = store.create(&(), document(1)).await.unwrap_err();
    assert_eq!(again, ConfigError::Conflict);
}
