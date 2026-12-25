use super::*;
use std::time::Duration;
use tokio::io::AsyncReadExt;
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

/// The transport's abort cases of `chatgpt-transcription-engine.test.ts`. Its request
/// fields are built in `nerve-workspace`, which also reads the credentials.
#[tokio::test]
async fn a_cancelled_recording_is_not_sent_or_is_aborted_without_a_retry() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/transcribe", listener.local_addr().unwrap());
    let (_bundle, config) = real_sidecar();
    let sidecar = Sidecar::start(config, Arc::new(Host));
    let request = || Transcription {
        url: url.clone(),
        access_token: "token".into(),
        account_id: "account".into(),
        fields: Vec::new(),
        file_name: "a.wav".into(),
        mime_type: "audio/wav".into(),
        audio: b"x".to_vec(),
    };
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    assert!(transcribe(&sidecar, request(), cancelled).await.is_err());
    let none = tokio::time::timeout(Duration::from_millis(200), listener.accept());
    assert!(none.await.is_err());

    // The service takes the request and never answers.
    let cancel = CancellationToken::new();
    let send = transcribe(&sidecar, request(), cancel.clone());
    let abort = async {
        let (socket, _) = listener.accept().await.unwrap();
        cancel.cancel();
        socket
    };
    let (answer, _socket) = tokio::join!(send, abort);
    assert!(answer.is_err());
    // undici may open a fresh connection after an abort; it must not carry a request.
    let again = tokio::time::timeout(Duration::from_millis(200), async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut byte = [0];
        socket.read(&mut byte).await.unwrap_or(0)
    });
    assert!(!matches!(again.await, Ok(read) if read > 0));
    sidecar.shutdown().await;
}
