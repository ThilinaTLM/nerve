use std::process::Command;

use super::*;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

/// A home holding what Node wrote (`tests/fixtures/secrets.mjs write`).
fn node_home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let secrets = home.path().join("secrets");
    fs::create_dir(&secrets).unwrap();
    for name in ["master.key", "credentials.enc", "account.blob"] {
        fs::copy(format!("{FIXTURES}/secrets/{name}"), secrets.join(name)).unwrap();
    }
    home
}

#[tokio::test]
async fn files_written_by_node_open() {
    let home = node_home();
    let store = SecretStore::new(home.path());
    store.validate().await.unwrap();
    assert_eq!(store.list().await.unwrap(), ["10", "A:ü", "b"]);
    assert_eq!(store.get("A:ü").await.unwrap().unwrap(), "\u{2028}😀");
    assert_eq!(store.get("absent").await.unwrap(), None);

    let blob = fs::read(home.path().join("secrets/account.blob")).unwrap();
    let key = MasterKey::load(home.path()).await.unwrap();
    let plaintext = open(&key, b"account_1", &blob[1..13], &blob[13..29], &blob[29..]).unwrap();
    assert_eq!(plaintext, br#"{"v":1,"secrets":{}}"#);
    let moved = open(&key, b"account_2", &blob[1..13], &blob[13..29], &blob[29..]);
    assert!(matches!(moved, Err(SecretError::Authentication)));
}

/// The way back: Node reads what this server writes.
#[tokio::test]
async fn node_opens_files_written_here() {
    let home = tempfile::tempdir().unwrap();
    let store = SecretStore::new(home.path());
    store.initialize().await.unwrap();
    store.set("provider:x:apiKey", "clé 😀").await.unwrap();
    let secrets = home.path().join("secrets");
    let key = MasterKey::load(home.path()).await.unwrap();
    let sealed = seal(&key, b"account_1", b"blob").unwrap();
    let blob = [&[1][..], &sealed.iv, &sealed.tag, &sealed.ciphertext].concat();
    fs::write(secrets.join("account.blob"), blob).unwrap();

    let output = Command::new("node")
        .arg(format!("{FIXTURES}/secrets.mjs"))
        .arg("read")
        .arg(&secrets)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["store"]["provider:x:apiKey"], "clé 😀");
    assert_eq!(value["account"], "blob");
}

#[tokio::test]
async fn files_are_private_and_in_the_released_shape() {
    let home = tempfile::tempdir().unwrap();
    let store = SecretStore::new(home.path());
    store.initialize().await.unwrap();
    let key = fs::read_to_string(home.path().join("secrets/master.key")).unwrap();
    assert_eq!(key.len(), 44);
    let text = fs::read_to_string(home.path().join("secrets/credentials.enc")).unwrap();
    assert!(text.starts_with("{\n  \"version\": 1,\n  \"algorithm\": \"A256GCM\",\n  \"iv\": \""));
    assert!(text.ends_with("\"\n}\n"));
    #[cfg(unix)]
    for name in ["master.key", "credentials.enc"] {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(home.path().join("secrets").join(name)).unwrap();
        assert_eq!(mode.permissions().mode() & 0o777, 0o600, "{name}");
    }
    // Initializing again keeps what is there.
    store.set("a", "1").await.unwrap();
    store.initialize().await.unwrap();
    assert_eq!(store.get("a").await.unwrap().unwrap(), "1");
}

#[tokio::test]
async fn concurrent_changes_are_not_lost() {
    let home = tempfile::tempdir().unwrap();
    let writes: Vec<_> = (0..20)
        .map(|n| SecretStore::new(home.path()).set(&format!("name{n:02}"), "v"))
        .collect();
    for write in writes {
        write.await.unwrap();
    }
    let store = SecretStore::new(home.path());
    assert_eq!(store.list().await.unwrap().len(), 20);
    store.delete("name00").await.unwrap();
    store.delete("absent").await.unwrap();
    assert_eq!(store.list().await.unwrap().len(), 19);
}

#[tokio::test]
async fn damage_is_reported_and_never_replaced() {
    let message = |result: Result<(), SecretError>| result.unwrap_err().to_string();
    let home = node_home();
    let store = SecretStore::new(home.path());
    let path = home.path().join("secrets/credentials.enc");
    let good = fs::read_to_string(&path).unwrap();
    let cases = [
        (
            good.replace("A256GCM", "none"),
            "Invalid encrypted credential envelope.",
        ),
        (
            good.replace("\"tag\": \"", "\"tag\": \"AAAA"),
            "Invalid encrypted credential nonce or tag.",
        ),
        (
            good.replace("\"data\": \"", "\"data\": \"AAAA"),
            "Unsupported state or unable to authenticate data",
        ),
    ];
    for (text, expected) in cases {
        fs::write(&path, &text).unwrap();
        assert_eq!(message(store.validate().await), expected);
        assert!(store.set("a", "b").await.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
    fs::write(&path, &good).unwrap();
    fs::write(home.path().join("secrets/master.key"), "c2hvcnQ=").unwrap();
    assert_eq!(message(store.validate().await), "Invalid Nerve master key.");
    fs::remove_file(home.path().join("secrets/master.key")).unwrap();
    assert_eq!(
        message(store.validate().await),
        "Nerve encrypted credential storage is incomplete."
    );
}
