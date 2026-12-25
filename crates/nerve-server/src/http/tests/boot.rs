use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, header};
use nerve_contracts::ServerLifecycle;
use serde_json::Value;

use super::*;
use crate::access::clock;
use crate::http::app::Front;
use crate::http::client::{ClientResolution, ConnInfo};
use crate::http::host::{HostAllowlist, NoHostSources};
use crate::lifecycle::Lifecycle;

const TOKEN: &str = "nt_local";

struct Starting(Lifecycle);

impl Controls for Starting {
    fn lifecycle(&self) -> &Lifecycle {
        &self.0
    }
    fn retry(self: Arc<Self>, _: Vec<String>) -> Option<ServerLifecycle> {
        None
    }
    fn rollback(self: Arc<Self>) -> Option<ServerLifecycle> {
        None
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    front: Arc<Front>,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let web = dir.path().join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<head></head>index").unwrap();
    std::fs::create_dir_all(dir.path().join("secrets")).unwrap();
    let access = AccessService::open(dir.path(), TOKEN.to_owned(), None, clock::system())
        .await
        .unwrap();
    let files = Arc::new(StaticFiles::new(Some(web), "127.0.0.1:43967".to_owned()));
    let controls = Arc::new(Starting(Lifecycle::new("now".to_owned())));
    let router = router(
        controls,
        ApiGate::Gate(access.gate()),
        Some(access),
        files,
    );
    let allowlist = HostAllowlist::new("127.0.0.1", "", Arc::new(NoHostSources));
    Fixture {
        _dir: dir,
        front: Front::new(allowlist, ClientResolution::default, router),
    }
}

async fn get_from(
    fixture: &Fixture,
    peer: &str,
    path: &str,
    pairs: &[(&str, &str)],
) -> (u16, HeaderMap, String) {
    let mut request = Request::builder().method(Method::GET).uri(path);
    if !pairs.iter().any(|(name, _)| *name == "host") {
        request = request.header("host", "127.0.0.1:43967");
    }
    for (name, value) in pairs {
        request = request.header(*name, *value);
    }
    let conn = ConnInfo {
        peer: Some(peer.parse().unwrap()),
        ..ConnInfo::default()
    };
    let response = fixture
        .front
        .handle(request.body(Body::empty()).unwrap(), conn)
        .await
        .unwrap();
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, headers, String::from_utf8_lossy(&body).into_owned())
}

async fn get_here(fixture: &Fixture, path: &str, pairs: &[(&str, &str)]) -> (u16, HeaderMap, String) {
    get_from(fixture, "127.0.0.1", path, pairs).await
}

fn keys(body: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(body).unwrap();
    let mut keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

#[tokio::test]
async fn gates_the_api_with_503_and_answers_the_session_while_starting() {
    let fixture = fixture().await;
    let bearer = format!("Bearer {TOKEN}");
    let auth = [("authorization", bearer.as_str())];
    let blocked = get_here(&fixture, "/api/projects", &auth).await;
    assert_eq!(blocked.0, 503);
    let body: Value = serde_json::from_str(&blocked.2).unwrap();
    assert_eq!(body["error"], "starting");
    assert_eq!(body["lifecycle"]["state"], "starting");
    for path in ["/api/lifecycle", "/api/projects"] {
        assert_eq!(get_here(&fixture, path, &[]).await.0, 401, "{path}");
    }
    let lifecycle = get_here(&fixture, "/api/lifecycle", &auth).await;
    let lifecycle: Value = serde_json::from_str(&lifecycle.2).unwrap();
    assert_eq!(lifecycle["state"], "starting");
    let session = get_here(&fixture, "/api/access/session", &auth).await;
    assert_eq!(session.0, 200);
}

#[tokio::test]
async fn keeps_public_and_authenticated_probes_minimal() {
    let fixture = fixture().await;
    let public = get_here(&fixture, "/health", &[]).await;
    assert_eq!(public.0, 200);
    assert_eq!(keys(&public.2), ["lifecycle", "status", "version"]);
    assert_eq!(get_here(&fixture, "/api/health", &[]).await.0, 401);
    let bearer = format!("Bearer {TOKEN}");
    let own = get_here(&fixture, "/api/health", &[("authorization", &bearer)]).await;
    assert_eq!(own.0, 200);
    assert_eq!(keys(&own.2), ["lifecycle", "status", "version"]);
}

#[tokio::test]
async fn rejects_a_rebinding_host_on_api_static_and_health_with_valid_credentials() {
    let fixture = fixture().await;
    let cookie = format!("nerve_token={TOKEN}");
    let headers = [("host", "evil.example"), ("cookie", cookie.as_str())];
    for path in ["/api/client-config", "/", "/health"] {
        assert_eq!(get_here(&fixture, path, &headers).await.0, 421, "{path}");
    }
}

#[tokio::test]
async fn static_responses_issue_no_cookie() {
    let fixture = fixture().await;
    let (status, headers, _) = get_here(&fixture, "/", &[]).await;
    assert_eq!(status, 200);
    assert_eq!(headers.get(header::SET_COOKIE), None);
    assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
}

#[tokio::test]
async fn exchanges_a_token_link_for_a_device_cookie_by_a_clean_redirect() {
    let fixture = fixture().await;
    let link = format!("/?token={TOKEN}&x=1");
    let (status, headers, _) = get_here(&fixture, &link, &[]).await;
    assert_eq!(status, 302);
    assert_eq!(headers[header::LOCATION], "/?x=1");
    assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
    let cookie = headers[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.starts_with("nerve_session=nd_dev_"), "{cookie}");
    let session = cookie.split(';').next().unwrap();
    let listed = get_here(&fixture, "/api/access/devices", &[("cookie", session)]).await;
    let listed: Value = serde_json::from_str(&listed.2).unwrap();
    let device = &listed["devices"][0];
    assert_eq!(device["name"], "Legacy link");
    assert_eq!(device["method"], "legacy-token");
    assert_eq!(device["current"], true);
    assert_eq!(get_here(&fixture, "/?token=nope", &[]).await.0, 200);
}

#[tokio::test]
async fn does_not_redeem_a_token_link_from_another_machine() {
    let fixture = fixture().await;
    let link = format!("/?token={TOKEN}");
    let (status, headers, _) = get_from(&fixture, "192.168.1.20", &link, &[]).await;
    assert_eq!(status, 200);
    assert_eq!(headers.get(header::SET_COOKIE), None);
}
