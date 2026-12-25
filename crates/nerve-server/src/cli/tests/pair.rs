use super::*;

#[test]
fn only_the_server_of_this_home_is_used() {
    let home = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join("secrets")).unwrap();
    std::fs::write(home.path().join("secrets/daemon-token"), "secret\n").unwrap();
    let daemon = |data_dir: &Path| {
        let body = json!({ "daemonId": "daemon_1", "pid": 1, "host": "0.0.0.0", "port": 4310,
            "url": "http://0.0.0.0:4310", "startedAt": "2026-01-01T00:00:00.000Z",
            "dataDir": data_dir, "version": "1.0.0" });
        std::fs::write(home.path().join("daemon.json"), body.to_string()).unwrap();
    };

    daemon(other.path());
    assert!(local_server(home.path()).is_none());
    daemon(home.path());
    let server = local_server(home.path()).unwrap();
    assert_eq!(
        (server.url.as_str(), server.token.as_str()),
        ("http://127.0.0.1:4310", "secret")
    );
}
