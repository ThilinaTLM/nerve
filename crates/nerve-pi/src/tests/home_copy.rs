use super::*;
use crate::accounts::repository::{self, NewAccount};
use nerve_storage::db::Db;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;

const TOKENS: [&str; 3] = [
    "provider-access-token",
    "provider-refresh-token",
    "account-refresh-token",
];

fn blob(secret: Option<&str>, state: bool) -> CredentialBlob {
    let secrets = secret
        .map(|secret| BTreeMap::from([("clientSecret".to_owned(), secret.to_owned())]))
        .unwrap_or_default();
    let mut blob = CredentialBlob::new(secrets);
    if state {
        blob.state = Some(json!({ "refreshToken": TOKENS[2] }));
        blob.granted_scopes = Some(vec!["s".into()]);
    }
    blob
}

struct Home {
    directory: tempfile::TempDir,
    /// Every sealed value that held a token.
    sealed: Vec<Vec<u8>>,
}

impl Home {
    fn path(&self) -> &Path {
        self.directory.path()
    }
}

/// A home with sign-ins, keys and accounts, as a crash would leave it: rows rewritten
/// several times, old data in free pages and in the WAL.
async fn signed_in_home() -> Home {
    let source = tempfile::tempdir().unwrap();
    let secrets = SecretStore::new(source.path());
    let oauth = json!({ "type": "oauth", "access": TOKENS[0], "refresh": TOKENS[1], "expires": 5 });
    for (name, value) in [
        ("provider:openai:apiKey", "typed-key".to_owned()),
        ("provider:anthropic:oauth", oauth.to_string()),
        ("installation:deviceId", "device".to_owned()),
    ] {
        secrets.set(name, &value).await.unwrap();
    }
    let old_store = std::fs::read(source.path().join("secrets/credentials.enc")).unwrap();
    std::fs::write(
        source.path().join("secrets/credentials.enc.tmp"),
        &old_store,
    )
    .unwrap();
    let key = MasterKey::load(source.path()).await.unwrap();
    std::fs::create_dir_all(source.path().join("data")).unwrap();
    Db::open(database(source.path()), Arc::new(|_| {}))
        .unwrap()
        .close();

    let db = Connection::open(database(source.path())).unwrap();
    db.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA secure_delete = OFF; PRAGMA wal_autocheckpoint = 0;",
    )
    .unwrap();
    let mut sealed = Vec::new();
    for (id, secret, state) in [
        ("both", Some("client-secret"), true),
        ("oauth", None, true),
        ("typed", Some("typed-token"), false),
        ("deleted", None, true),
    ] {
        let mut account = NewAccount {
            id: id.into(),
            kind: "svc".into(),
            name: id.into(),
            expires_at: Some("2027-01-01T00:00:00.000Z".into()),
            created_at: "now".into(),
            updated_at: "now".into(),
            ..NewAccount::default()
        };
        account.credential = Some(seal_credential(&key, id, &blob(secret, state)).unwrap());
        repository::insert(&db, &account).unwrap();
        if state {
            sealed.extend(account.credential);
        }
    }
    db.execute_batch("PRAGMA wal_checkpoint(FULL)").unwrap();
    for id in ["both", "oauth"] {
        let next = seal_credential(
            &key,
            id,
            &blob((id == "both").then_some("client-secret"), true),
        )
        .unwrap();
        let sql = "UPDATE account SET credential = ? WHERE id = ?";
        db.execute(sql, params![next, id]).unwrap();
        sealed.push(next);
    }
    repository::delete(&db, "deleted").unwrap();

    // Copied while the connection is open, so the copy has a WAL.
    let copy = tempfile::tempdir().unwrap();
    for directory in ["data", "secrets"] {
        std::fs::create_dir_all(copy.path().join(directory)).unwrap();
        for entry in std::fs::read_dir(source.path().join(directory)).unwrap() {
            let entry = entry.unwrap();
            let target = copy.path().join(directory).join(entry.file_name());
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
    Home {
        directory: copy,
        sealed,
    }
}

fn contains(bytes: &[u8], wanted: &[u8]) -> bool {
    bytes.windows(wanted.len()).any(|window| window == wanted)
}

/// The files of the home that hold a token or any 16 bytes of a ciphertext that had one.
fn traces(home: &Path, sealed: &[Vec<u8>]) -> Vec<String> {
    let mut found = Vec::new();
    let mut directories = vec![home.to_path_buf()];
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let plain = TOKENS.iter().any(|token| {
                contains(&bytes, token.as_bytes())
                    || contains(
                        &bytes,
                        nerve_compat::base64::encode(token.as_bytes()).as_bytes(),
                    )
            });
            let cipher = sealed
                .iter()
                .any(|blob| blob.windows(16).any(|window| contains(&bytes, window)));
            if plain || cipher {
                found.push(path.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
    }
    found.sort();
    found
}

#[tokio::test]
async fn removes_every_sign_in_and_every_trace_of_it() {
    let home = signed_in_home().await;
    let before = traces(home.path(), &home.sealed);
    assert!(before.contains(&"nerve.sqlite".into()) && before.contains(&"nerve.sqlite-wal".into()));

    let none = Path::new("/nonexistent");
    let removed = remove_sign_ins(home.path(), none).await.unwrap();
    assert_eq!(removed.providers, ["anthropic"]);
    assert_eq!(removed.accounts, ["both", "oauth"]);
    assert!(removed.unreadable.is_empty());
    assert!(traces(home.path(), &home.sealed).is_empty());
    for left in [
        "data/nerve.sqlite-wal",
        "data/nerve.sqlite-shm",
        "secrets/credentials.enc.tmp",
    ] {
        assert!(!home.path().join(left).exists(), "{left}");
    }

    let secrets = SecretStore::new(home.path());
    assert_eq!(
        secrets.list().await.unwrap(),
        ["installation:deviceId", "provider:openai:apiKey"]
    );
    let key = MasterKey::load(home.path()).await.unwrap();
    let db = Connection::open(database(home.path())).unwrap();
    let free: i64 = db
        .query_row("PRAGMA freelist_count", [], |row| row.get(0))
        .unwrap();
    assert_eq!(free, 0);
    let row = |id| repository::get(&db, id).unwrap().unwrap();
    assert!(!row("oauth").has_credential);
    assert_eq!(row("both").status.name(), "needs_sign_in");
    assert_eq!(row("both").expires_at, None);
    let kept = repository::read_credential(&db, "both").unwrap().unwrap();
    assert_eq!(
        open_credential(&key, "both", &kept).unwrap(),
        blob(Some("client-secret"), false)
    );
    assert_eq!(row("typed").status.name(), "ready");
}

#[tokio::test]
async fn refuses_the_real_home_a_locked_home_and_a_missing_key_without_writing() {
    let home = signed_in_home().await;
    let store = || std::fs::read(home.path().join("secrets/credentials.enc")).unwrap();
    let before = store();
    let none = Path::new("/nonexistent");
    let error = remove_sign_ins(home.path(), home.path()).await.unwrap_err();
    assert!(error.0.contains("real Nerve home"), "{error}");
    let lock = HomeLock::try_acquire(&home.path().realpath().unwrap()).unwrap();
    assert!(remove_sign_ins(home.path(), none).await.is_err());
    drop(lock);
    let key = home.path().join("secrets/master.key");
    std::fs::write(&key, nerve_compat::base64::encode(&[9; 32])).unwrap();
    assert!(remove_sign_ins(home.path(), none).await.is_err());
    assert_eq!(store(), before);
    assert!(home.path().join("secrets/credentials.enc.tmp").exists());
}

#[tokio::test]
async fn copies_one_api_key_and_nothing_else() {
    let source = signed_in_home().await;
    let target = tempfile::tempdir().unwrap();
    let none = Path::new("/nonexistent");
    copy_key_into(source.path(), target.path(), "openai", none)
        .await
        .unwrap();
    let secrets = SecretStore::new(target.path());
    assert_eq!(secrets.list().await.unwrap(), ["provider:openai:apiKey"]);
    assert!(!database(target.path()).exists());
    let missing = copy_key_into(source.path(), target.path(), "anthropic", none).await;
    assert!(missing.is_err());
}

#[tokio::test]
async fn copies_keys_and_typed_secrets_but_never_a_refresh_token() {
    let source = signed_in_home().await;
    let target = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(target.path().join("data")).unwrap();
    Db::open(database(target.path()), Arc::new(|_| {}))
        .unwrap()
        .close();
    let secrets = SecretStore::new(target.path());
    secrets.set("provider:local:apiKey", "own").await.unwrap();
    for (home, config) in [(source.path(), "source"), (target.path(), "own")] {
        std::fs::create_dir_all(home.join("config")).unwrap();
        std::fs::write(home.join("config/providers.json"), config).unwrap();
    }
    let db = Connection::open(database(source.path())).unwrap();
    let key = MasterKey::load(source.path()).await.unwrap();
    let mut failed = blob(Some("typed-token"), false);
    failed.error = Some("Refused.".into());
    let failed = seal_credential(&key, "typed", &failed).unwrap();
    let sql = "UPDATE account SET credential = ? WHERE id = 'typed'";
    db.execute(sql, params![failed]).unwrap();
    drop(db);
    let none = Path::new("/nonexistent");

    let copied = copy_into(source.path(), target.path(), false, none)
        .await
        .unwrap();
    assert_eq!(copied.api_keys, ["provider:openai:apiKey"]);
    assert!(copied.oauth.is_empty());
    assert!(copied.provider_config);
    let config = |name: &str| std::fs::read_to_string(target.path().join("config").join(name));
    assert_eq!(config("providers.json").unwrap(), "source");
    assert_eq!(config("providers.json.bak").unwrap(), "own");
    assert_eq!((copied.accounts, copied.need_sign_in), (3, 2));
    assert_eq!(
        secrets.list().await.unwrap(),
        ["provider:local:apiKey", "provider:openai:apiKey"]
    );

    let copied = copy_into(source.path(), target.path(), true, none)
        .await
        .unwrap();
    assert_eq!(
        copied.oauth,
        [Session {
            provider: "anthropic".into(),
            expires: 5
        }]
    );
    let oauth = secrets
        .get("provider:anthropic:oauth")
        .await
        .unwrap()
        .unwrap();
    assert!(oauth.contains(TOKENS[0]) && !oauth.contains(TOKENS[1]));
    assert!(oauth.contains(NO_REFRESH_TOKEN));

    let key = MasterKey::load(target.path()).await.unwrap();
    let db = Connection::open(database(target.path())).unwrap();
    let sealed = repository::read_credential(&db, "typed").unwrap().unwrap();
    assert_eq!(
        open_credential(&key, "typed", &sealed).unwrap(),
        blob(Some("typed-token"), false)
    );
    assert!(repository::read_credential(&db, "oauth").unwrap().is_none());
    assert!(
        copy_into(source.path(), source.path(), false, none)
            .await
            .is_err()
    );
}
