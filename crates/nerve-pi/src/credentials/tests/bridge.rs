use super::*;
use nerve_storage::secrets::SecretStore;

fn host() -> (tempfile::TempDir, BridgeHost) {
    let home = tempfile::tempdir().unwrap();
    let store = Arc::new(CredentialStore::new(SecretStore::new(home.path())));
    let path = home.path().join("cache/pi-ai-models.json");
    (
        home,
        BridgeHost::new(
            store,
            path,
            Arc::new(crate::test_support::Recorder::default()),
        ),
    )
}

async fn ask(host: &BridgeHost, method: &str, params: Value) -> Result<Value, WireError> {
    host.request(method.into(), params, CancellationToken::new())
        .await
}

#[tokio::test]
async fn a_cancelled_wait_takes_no_lease_and_exit_releases_the_held_ones() {
    let (_home, host) = host();
    let locked = ask(&host, "cred.lock", json!({ "provider": "p" }))
        .await
        .unwrap();
    assert_eq!(locked["credential"], Value::Null);
    let cancel = CancellationToken::new();
    cancel.cancel();
    let waiting = host
        .request("cred.lock".into(), json!({ "provider": "p" }), cancel)
        .await;
    assert_eq!(waiting.unwrap_err().code, ErrorCode::Cancelled);
    assert!(host.lease_age().is_some());
    host.exited();
    assert!(host.lease_age().is_none());
    ask(&host, "cred.lock", json!({ "provider": "p" }))
        .await
        .unwrap();
}

#[tokio::test]
async fn catalogs_are_cached_in_one_file_and_damage_reads_as_empty() {
    let (home, host) = host();
    let path = home.path().join("cache/pi-ai-models.json");
    let entry = json!({ "models": [], "checkedAt": 5 });
    ask(
        &host,
        "models.write",
        json!({ "provider": "p", "entry": entry.clone() }),
    )
    .await
    .unwrap();
    let read = ask(&host, "models.read", json!({ "provider": "p" }))
        .await
        .unwrap();
    assert_eq!(read, json!({ "entry": entry }));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    std::fs::write(&path, "nonsense").unwrap();
    let read = ask(&host, "models.read", json!({ "provider": "p" }))
        .await
        .unwrap();
    assert_eq!(read, json!({ "entry": null }));
}
