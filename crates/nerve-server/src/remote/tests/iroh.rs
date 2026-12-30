use super::*;

#[tokio::test]
async fn the_key_survives_a_restart_and_a_damaged_one_is_not_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("iroh-key");
    let made = load_or_create(&path).await.unwrap();
    let read = load_or_create(&path).await.unwrap();
    assert_eq!(made.address(), read.address());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    std::fs::write(&path, "nonsense").unwrap();
    assert!(load_or_create(&path).await.is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "nonsense");
}
