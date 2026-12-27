use super::*;

#[tokio::test]
async fn a_fresh_home_gets_a_token_that_stays() {
    let parent = tempfile::tempdir().unwrap();
    let home = parent.path().join("home");
    let token = ensure_local_token(&home).await.unwrap();
    assert!(token.starts_with("nt_") && token.len() == 46, "{token}");
    assert_eq!(
        fs::read_to_string(home.join("secrets/daemon-token")).unwrap(),
        format!("{token}\n")
    );
    assert_eq!(ensure_local_token(&home).await.unwrap(), token);
    let rotated = rotate_local_token(&home).await.unwrap();
    assert_ne!(rotated, token);
    assert_eq!(ensure_local_token(&home).await.unwrap(), rotated);
}

#[tokio::test]
async fn an_existing_home_never_gets_a_new_token() {
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join("manifest.json"),
        r#"{"format":"nerve-home","version":2,"homeClass":"standard"}"#,
    )
    .unwrap();
    let code = |error: StorageError| error.code();
    assert_eq!(
        ensure_local_token(home.path()).await.map_err(code),
        Err("TOKEN_MISSING")
    );
    fs::create_dir(home.path().join("secrets")).unwrap();
    fs::write(home.path().join("secrets/daemon-token"), " \n").unwrap();
    assert_eq!(
        ensure_local_token(home.path()).await.map_err(code),
        Err("TOKEN_EMPTY")
    );
}

#[tokio::test]
async fn an_empty_token_of_a_crashed_first_start_is_replaced() {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir(home.path().join("secrets")).unwrap();
    fs::write(home.path().join("secrets/daemon-token"), "").unwrap();
    assert!(
        ensure_local_token(home.path())
            .await
            .unwrap()
            .starts_with("nt_")
    );
    let secrets: Vec<_> = fs::read_dir(home.path().join("secrets"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(secrets, ["daemon-token"]);
}

#[tokio::test]
async fn an_unsupported_home_is_left_untouched() {
    let home = tempfile::tempdir().unwrap();
    fs::write(home.path().join("foreign"), "").unwrap();
    let error = ensure_local_token(home.path()).await.unwrap_err();
    assert_eq!(error.code(), "HOME_UNSUPPORTED");
    assert!(!home.path().join("secrets").exists());
}
