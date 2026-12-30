use std::path::Path;

use axum::body::to_bytes;
use axum::http::Request;
use nerve_contracts::Project;
use tower::ServiceExt as _;

use super::*;

struct One(String);

impl Projects for One {
    fn get(&self, id: &str) -> Option<Project> {
        self.list().into_iter().find(|project| project.id == id)
    }

    fn list(&self) -> Vec<Project> {
        serde_json::from_value(json!([{
            "id": "p", "name": "p", "directory": self.0,
            "createdAt": "2026-01-01T00:00:00.000Z",
            "updatedAt": "2026-01-01T00:00:00.000Z",
        }]))
        .unwrap_or_default()
    }
}

fn app(root: &Path) -> Router {
    let projects: Arc<dyn Projects> = Arc::new(One(root.to_string_lossy().into_owned()));
    router(Routes {
        images: root.join("images"),
        previews: HtmlPreviews::new(projects.clone()),
        icons: ProjectIcons::new(projects.clone()),
        badges: Badges::new(Default::default(), nerve_net::NetworkSettings::process()),
        projects,
    })
    .layer(Extension(ConnInfo::default()))
}

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    header: Option<(&str, &str)>,
    body: &str,
) -> (StatusCode, HeaderMap, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("host", "localhost:43967");
    if let Some((name, value)) = header {
        request = request.header(name, value);
    }
    let request = request.body(Body::from(body.to_owned())).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX).await.unwrap();
    (
        parts.status,
        parts.headers,
        String::from_utf8_lossy(&body).into_owned(),
    )
}

#[tokio::test]
async fn a_preview_is_a_read_only_capability_until_it_is_revoked() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("demo.html"), "saved").unwrap();
    std::fs::write(root.path().join("demo.mjs"), "export const value = 1;").unwrap();
    let app = app(root.path());
    let input = r#"{"projectId":"p","path":"demo.html","text":"<h1>draft</h1>"}"#;
    let (status, _, created) =
        send(&app, "POST", "/api/filesystem/html-preview", None, input).await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let created: Value = serde_json::from_str(&created).unwrap();
    let (id, url) = (
        created["id"].as_str().unwrap(),
        created["url"].as_str().unwrap(),
    );

    let (status, headers, document) = send(&app, "GET", url, None, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(document.contains("draft"));
    let policy = headers["content-security-policy"].to_str().unwrap();
    assert!(policy.contains("sandbox allow-scripts"));
    assert!(policy.contains("http://localhost:43967/html-preview/"));
    let module = format!("/html-preview/{id}/assets/demo.mjs");
    let (status, headers, _) = send(&app, "GET", &module, None, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["access-control-allow-origin"], "*");
    assert_eq!(send(&app, "HEAD", url, None, "").await.0, StatusCode::OK);
    assert_eq!(
        send(&app, "POST", url, None, "").await.0,
        StatusCode::METHOD_NOT_ALLOWED
    );
    let page = format!("/html-preview/{id}/assets/demo.html");
    assert_eq!(
        send(&app, "GET", &page, None, "").await.0,
        StatusCode::NOT_FOUND
    );

    let revoke = format!("/api/filesystem/html-preview/{id}");
    assert_eq!(
        send(&app, "DELETE", &revoke, None, "").await.0,
        StatusCode::NO_CONTENT
    );
    let (status, headers, _) = send(&app, "GET", url, None, "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(headers["cache-control"], "no-store");
}

#[tokio::test]
async fn an_icon_is_cached_by_the_client_and_revalidated() {
    let root = tempfile::tempdir().unwrap();
    let app = app(root.path());
    std::fs::write(
        root.path().join("favicon.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"></svg>"#,
    )
    .unwrap();
    let path = "/api/projects/p/icon";
    let (status, headers, _) = send(&app, "GET", path, None, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/svg+xml");
    assert_eq!(headers["cache-control"], "private, max-age=86400");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    let etag = headers["etag"].to_str().unwrap();
    let matching = Some(("if-none-match", etag));
    assert_eq!(
        send(&app, "GET", path, matching, "").await.0,
        StatusCode::NOT_MODIFIED
    );
}

#[tokio::test]
async fn only_badges_come_from_the_web() {
    let root = tempfile::tempdir().unwrap();
    let app = app(root.path());
    for (address, expected) in [
        ("https://x.test/photo.png", "NOT_A_BADGE"),
        ("https://127.0.0.1/badge.svg", "BADGE_UNAVAILABLE"),
    ] {
        let uri = format!("/api/badge?url={address}");
        let (status, _, body) = send(&app, "GET", &uri, None, "").await;
        assert!(!status.is_success());
        assert!(body.contains(expected), "{body}");
    }
}
