use axum::body::to_bytes;

use super::*;

fn client(files: &[(&str, &str)]) -> (tempfile::TempDir, StaticFiles) {
    let dir = tempfile::tempdir().unwrap();
    for (name, body) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    let files = StaticFiles::new(Some(dir.path().to_owned()), "127.0.0.1:1".to_owned());
    (dir, files)
}

async fn text(response: Response) -> String {
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8_lossy(&body).into_owned()
}

fn header_of(response: &Response, name: header::HeaderName) -> Option<&str> {
    response.headers().get(name).map(|v| v.to_str().unwrap())
}

#[tokio::test]
async fn marks_the_page_and_keeps_versioned_files_for_good() {
    let (_dir, files) = client(&[
        ("index.html", "<head></head>"),
        ("0123456789abcdef/app.wasm", "plain"),
        ("0123456789abcdef/app.wasm.br", "small"),
    ]);
    let page = files.serve("/", true).await;
    assert_eq!(header_of(&page, header::CACHE_CONTROL), Some("no-cache"));
    assert!(text(page).await.contains(DAEMON_MARKER));

    let wasm = files.serve("/0123456789abcdef/app.wasm", true).await;
    assert_eq!(
        header_of(&wasm, header::CONTENT_TYPE),
        Some("application/wasm")
    );
    assert_eq!(header_of(&wasm, header::CONTENT_ENCODING), Some("br"));
    assert_eq!(
        header_of(&wasm, header::CACHE_CONTROL),
        Some("public, max-age=31536000, immutable")
    );
    assert_eq!(text(wasm).await, "small");
    assert_eq!(
        text(files.serve("/0123456789abcdef/app.wasm", false).await).await,
        "plain"
    );
}

#[tokio::test]
async fn an_unknown_path_is_the_app_and_an_unknown_file_is_missing() {
    let (_dir, files) = client(&[("index.html", "<head></head>app")]);
    assert!(
        text(files.serve("/conversations/1", false).await)
            .await
            .contains("app")
    );
    assert_eq!(
        files.serve("/missing.js", false).await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn without_a_web_client_the_built_in_page_answers() {
    let files = StaticFiles::new(None, "127.0.0.1:7".to_owned());
    let page = files.serve("/", false).await;
    assert_eq!(page.status(), StatusCode::OK);
    assert!(text(page).await.contains("http://127.0.0.1:7"));
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlink_out_of_the_directory_is_not_followed() {
    let (dir, files) = client(&[("index.html", "<head></head>")]);
    let outside = tempfile::NamedTempFile::new().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("secret.txt")).unwrap();
    assert_eq!(
        files.serve("/secret.txt", false).await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn serves_nested_files_with_a_policy_that_talks_only_to_its_origin() {
    let (_dir, files) = client(&[
        ("index.html", "safe index"),
        ("assets/app.js", "safe asset"),
    ]);
    let response = files.serve("/assets/app.js", false).await;
    let csp = header_of(&response, header::CONTENT_SECURITY_POLICY)
        .unwrap()
        .to_owned();
    assert_eq!(text(response).await, "safe asset");
    assert!(csp.contains("img-src 'self' data: blob: https:"), "{csp}");
    assert!(csp.contains("script-src 'self' 'unsafe-inline'"));
    assert!(!csp.contains("'unsafe-eval'"));
    assert!(csp.contains("connect-src 'self' ws: wss:;"));
}

#[tokio::test]
async fn refuses_a_sibling_directory_that_shares_the_prefix() {
    let root = tempfile::tempdir().unwrap();
    let (web, sibling) = (root.path().join("web"), root.path().join("web-evil"));
    std::fs::create_dir_all(&web).unwrap();
    std::fs::create_dir_all(&sibling).unwrap();
    std::fs::write(web.join("index.html"), "safe index").unwrap();
    std::fs::write(sibling.join("secret.txt"), "outside secret").unwrap();
    let files = StaticFiles::new(Some(web.clone()), "127.0.0.1:1".to_owned());
    let traversal = files.serve("/../web-evil/secret.txt", false).await;
    assert_ne!(text(traversal).await, "outside secret");

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&sibling, web.join("linked")).unwrap();
        let linked = files.serve("/linked/secret.txt", false).await;
        assert_eq!(linked.status(), StatusCode::NOT_FOUND);
    }
}
