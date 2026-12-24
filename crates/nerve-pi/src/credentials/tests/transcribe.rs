use super::*;
use crate::sidecar::{HostFuture, SidecarHost};
use crate::test_support::{fake_service, real_sidecar};

struct Host;

impl SidecarHost for Host {
    fn request(&self, _: String, _: Value, _: CancellationToken) -> HostFuture<'_> {
        Box::pin(async { Ok(json!({})) })
    }
}

#[tokio::test]
async fn the_recording_reaches_the_service_through_the_sidecar() {
    let origin = fake_service(|hit| {
        let complete = hit.body.contains("spoken-bytes") && hit.body.contains("duration_ms");
        let authorized = hit.authorization.as_deref() == Some("Bearer token");
        (418, json!({ "ok": complete && authorized }))
    })
    .await;
    let (_bundle, config) = real_sidecar();
    let sidecar = Sidecar::start(config, Arc::new(Host));
    let request = Transcription {
        url: format!("{origin}/transcribe"),
        access_token: "token".into(),
        account_id: "account".into(),
        fields: vec![("duration_ms".into(), "1000".into())],
        file_name: "a.webm".into(),
        mime_type: "audio/webm".into(),
        audio: b"spoken-bytes".to_vec(),
    };
    let response = transcribe(&sidecar, request, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(response.status, 418);
    assert_eq!(response.body, r#"{"ok":true}"#);
    sidecar.shutdown().await;
}
