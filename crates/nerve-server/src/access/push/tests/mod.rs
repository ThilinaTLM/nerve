use std::sync::Mutex;

use axum::Router;
use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use nerve_contracts::{
    AccessPresenceReportParams, ConversationSummary, DeviceKind, DeviceMethod, PushSubscription,
};
use serde_json::{Value, json};
use web_push_native::p256::SecretKey;
use web_push_native::p256::elliptic_curve::Generate;
use web_push_native::p256::elliptic_curve::sec1::ToSec1Point;

use super::*;
use crate::access::clock;
use crate::access::devices::NewDevice;

const AUTH: [u8; 16] = [7; 16];

struct Names;
impl ProjectNames for Names {
    fn project_name(&self, _: &str) -> Option<String> {
        Some("nerve".into())
    }
}

/// Answers with `status` and keeps what it received.
async fn push_service(status: StatusCode) -> (String, Arc<Mutex<Vec<(HeaderMap, Bytes)>>>) {
    let received: Arc<Mutex<Vec<(HeaderMap, Bytes)>>> = Arc::default();
    let sink = received.clone();
    let router = Router::new().route(
        "/push",
        post(move |headers: HeaderMap, body: Bytes| {
            sink.lock().unwrap().push((headers, body));
            async move { status }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/push", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    (url, received)
}

async fn paired(
    home: &std::path::Path,
    endpoint: &str,
    secret: &SecretKey,
) -> (PushService, String) {
    let devices = Arc::new(
        DeviceStore::open(home.join("devices.json"), clock::system())
            .await
            .unwrap(),
    );
    let created = devices
        .create(NewDevice {
            name: "Phone",
            kind: DeviceKind::Mobile,
            method: DeviceMethod::Pairing,
            ip: None,
            user_agent: None,
            iroh_key: None,
        })
        .await
        .unwrap();
    let id = created.0.id.clone();
    let service = PushService::new(devices, home.join("vapid.json"), clock::system());
    let point = secret.public_key().to_sec1_point(false);
    let subscription: PushSubscription = serde_json::from_value(json!({
        "endpoint": endpoint,
        "keys": { "p256dh": URL_SAFE_NO_PAD.encode(point), "auth": URL_SAFE_NO_PAD.encode(AUTH) },
    }))
    .unwrap();
    service.subscribe(&id, subscription).await.unwrap();
    (service, id)
}

fn summary(status: &str) -> ConversationSummary {
    serde_json::from_value(json!({
        "id": "conv_1", "projectId": "proj_1", "parentConversationId": null,
        "parentToolCallId": null, "title": "Fix \u{e002}", "status": status,
        "statusClearedAt": null, "paused": false, "pinnedAt": null, "completedAt": null,
        "lastUserMessageAt": null, "createdAt": "2026-01-01T00:00:00.000Z",
        "updatedAt": "2026-01-01T00:00:00.000Z", "references": [], "childCount": 0,
        "pendingWork": false, "pendingInput": null,
    }))
    .unwrap()
}

#[tokio::test]
async fn a_finished_turn_reaches_a_device_encrypted_unless_someone_watches() {
    let home = tempfile::tempdir().unwrap();
    let secret = SecretKey::generate();
    let (url, received) = push_service(StatusCode::CREATED).await;
    let (service, _) = paired(home.path(), &url, &secret).await;
    service.seed([summary("running")], Arc::new(Names));
    service.observe(&summary("idle"));
    service.settled().await;

    let (headers, body) = received.lock().unwrap().pop().unwrap();
    assert_eq!(headers["urgency"], "normal");
    assert_eq!(headers["ttl"], "86400");
    assert!(
        headers["authorization"]
            .to_str()
            .unwrap()
            .starts_with("vapid t=")
    );
    let plain = web_push_native::decrypt(body.to_vec(), &secret, &AUTH).unwrap();
    let payload: Value = serde_json::from_slice(&plain).unwrap();
    assert_eq!(payload["reason"], "finished");
    assert_eq!(payload["conversationTitle"], "Fix (image)");
    assert_eq!(payload["projectName"], "nerve");

    service.report_presence(
        "socket",
        AccessPresenceReportParams {
            active: true,
            muted: false,
        },
    );
    service.observe(&summary("running"));
    service.observe(&summary("failed"));
    service.release("socket");
    service.note_user_stop("conv_1");
    service.observe(&summary("running"));
    service.observe(&summary("interrupted"));
    service.settled().await;
    assert!(received.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_gone_subscription_is_removed_and_the_keys_stay() {
    let home = tempfile::tempdir().unwrap();
    let (url, _) = push_service(StatusCode::GONE).await;
    let (service, id) = paired(home.path(), &url, &SecretKey::generate()).await;
    let key = service.state(&id).await.unwrap().public_key;
    let error = service.send_test(&id).await.unwrap_err();
    assert_eq!(error.code, "PUSH_FAILED");
    let state = service.state(&id).await.unwrap();
    assert!(!state.subscribed);
    let reopened = vapid::load_or_create(&home.path().join("vapid.json"))
        .await
        .unwrap();
    assert_eq!(reopened.public_key, key);
}

#[tokio::test]
async fn a_redirect_from_a_push_service_is_not_followed() {
    let (elsewhere, followed) = push_service(StatusCode::CREATED).await;
    let router = Router::new().route(
        "/push",
        post(move || async move { axum::response::Redirect::temporary(&elsewhere) }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/push", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });

    let home = tempfile::tempdir().unwrap();
    let (service, device) = paired(home.path(), &endpoint, &SecretKey::generate()).await;

    assert!(service.send_test(&device).await.is_err());
    assert!(followed.lock().unwrap().is_empty());
}

/// The payload of the next request the push service got.
fn take(received: &Mutex<Vec<(HeaderMap, Bytes)>>, secret: &SecretKey) -> (HeaderMap, Value) {
    let (headers, body) = received.lock().unwrap().remove(0);
    let plain = web_push_native::decrypt(body.to_vec(), secret, &AUTH).unwrap();
    (headers, serde_json::from_slice(&plain).unwrap())
}

#[tokio::test]
async fn an_input_edge_opens_the_asking_sub_agent_urgently() {
    let home = tempfile::tempdir().unwrap();
    let secret = SecretKey::generate();
    let (url, received) = push_service(StatusCode::CREATED).await;
    let (service, _) = paired(home.path(), &url, &secret).await;
    service.seed([summary("running")], Arc::new(Names));
    let mut waiting = serde_json::to_value(summary("waiting")).unwrap();
    waiting["pendingInput"] = json!({
        "conversationId": "child", "conversationTitle": "Researcher",
        "toolCallId": "t1", "kind": "approval",
    });
    service.observe(&serde_json::from_value(waiting).unwrap());
    service.settled().await;

    let (headers, payload) = take(&received, &secret);
    assert_eq!(headers["urgency"], "high");
    assert_eq!(payload["reason"], "input");
    assert_eq!(payload["inputKind"], "approval");
    assert_eq!(payload["openConversationId"], "child");
    assert_eq!(payload["subAgentTitle"], "Researcher");
}

#[tokio::test]
async fn stays_quiet_for_the_baseline_new_conversations_and_muted_clients() {
    let home = tempfile::tempdir().unwrap();
    let secret = SecretKey::generate();
    let (url, received) = push_service(StatusCode::CREATED).await;
    let (service, _) = paired(home.path(), &url, &secret).await;
    service.seed([summary("failed")], Arc::new(Names));
    service.observe(&summary("failed"));
    let mut other = summary("failed");
    other.id = "other".into();
    service.observe(&other);
    service.report_presence(
        "muted",
        AccessPresenceReportParams {
            active: false,
            muted: true,
        },
    );
    service.observe(&summary("running"));
    service.observe(&summary("failed"));
    service.settled().await;
    assert!(received.lock().unwrap().is_empty());

    service.release("muted");
    service.observe(&summary("running"));
    service.observe(&summary("failed"));
    service.settled().await;
    let (headers, _) = take(&received, &secret);
    assert_eq!(headers["urgency"], "high");
}

#[tokio::test]
async fn a_user_stop_silences_the_edge_for_30_seconds_only() {
    let home = tempfile::tempdir().unwrap();
    let (url, received) = push_service(StatusCode::CREATED).await;
    let secret = SecretKey::generate();
    let (first, id) = paired(home.path(), &url, &secret).await;
    drop(first);
    let now = Arc::new(std::sync::atomic::AtomicI64::new(1_000));
    let at = now.clone();
    let clock: crate::access::clock::Clock =
        Arc::new(move || at.load(std::sync::atomic::Ordering::SeqCst));
    let devices = DeviceStore::open(home.path().join("devices.json"), clock.clone())
        .await
        .unwrap();
    assert!(devices.push_subscription(&id).is_some());
    let service = PushService::new(Arc::new(devices), home.path().join("vapid.json"), clock);
    service.seed([summary("running")], Arc::new(Names));
    service.note_user_stop("conv_1");
    service.observe(&summary("interrupted"));
    service.settled().await;
    assert!(received.lock().unwrap().is_empty());

    service.observe(&summary("running"));
    service.note_user_stop("conv_1");
    now.fetch_add(STOP_SUPPRESSION_MS + 1, std::sync::atomic::Ordering::SeqCst);
    service.observe(&summary("interrupted"));
    service.settled().await;
    assert_eq!(received.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn another_failure_keeps_the_subscription_and_no_subscription_is_a_conflict() {
    let home = tempfile::tempdir().unwrap();
    let (url, _) = push_service(StatusCode::INTERNAL_SERVER_ERROR).await;
    let (service, id) = paired(home.path(), &url, &SecretKey::generate()).await;
    service.seed([summary("running")], Arc::new(Names));
    service.observe(&summary("idle"));
    service.settled().await;
    assert!(service.state(&id).await.unwrap().subscribed);

    let error = service.send_test("dev_none").await.unwrap_err();
    assert_eq!(error.status.as_u16(), 409);
    assert!(!service.state("dev_none").await.unwrap().subscribed);
}

#[tokio::test]
async fn a_test_push_says_so_and_the_keys_are_private() {
    let home = tempfile::tempdir().unwrap();
    let secret = SecretKey::generate();
    let (url, received) = push_service(StatusCode::CREATED).await;
    let (service, id) = paired(home.path(), &url, &secret).await;
    service.send_test(&id).await.unwrap();
    assert_eq!(take(&received, &secret).1, json!({ "type": "test" }));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let metadata = std::fs::metadata(home.path().join("vapid.json")).unwrap();
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
    }
}
