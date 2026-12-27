use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use futures::StreamExt;
use nerve_contracts::{PackDefinition, SpeechSettings};
use nerve_workspace::ports::Notices;
use nerve_workspace::voice::{PackFiles, SpeechFiles, SpeechModel, SpeechModels};
use tower::ServiceExt as _;

use super::*;

/// Speaks two samples per sentence, or fails once told to.
struct Fake(Arc<AtomicBool>);

#[async_trait]
impl SpeechModels for Fake {
    fn available(&self) -> bool {
        true
    }
    async fn load(
        &self,
        _files: SpeechFiles,
        _cancel: CancellationToken,
    ) -> Result<Box<dyn SpeechModel>, String> {
        Ok(Box::new(Fake(self.0.clone())))
    }
}

#[async_trait]
impl SpeechModel for Fake {
    async fn synthesize(
        &self,
        _text: String,
        _voice: String,
        _speed: f32,
        _cancel: CancellationToken,
    ) -> Result<(u32, Vec<i16>), String> {
        if self.0.load(Ordering::SeqCst) {
            return Err("synthesis broke".to_owned());
        }
        Ok((24_000, vec![1, -2]))
    }
    async fn close(&self) {}
}

struct Installed(Vec<PackDefinition>);

impl PackFiles for Installed {
    fn catalog(&self) -> &[PackDefinition] {
        &self.0
    }
    fn status(&self, _pack_id: &str) -> PackInstallStatus {
        PackInstallStatus::Installed
    }
    fn directory(&self, pack_id: &str) -> Option<PathBuf> {
        Some(PathBuf::from("/packs").join(pack_id))
    }
    fn runtime_library(&self, pack_id: &str) -> Option<PathBuf> {
        Some(self.directory(pack_id)?.join("lib.so"))
    }
}

struct Silent;

impl Notices for Silent {
    fn publish(&self, _kind: &str, _data: Value) {}
    fn publish_ephemeral(&self, _kind: &str, _data: Value) {}
}

fn speech(broken: Arc<AtomicBool>) -> Speech {
    speech_when(true, broken)
}

fn speech_when(enabled: bool, broken: Arc<AtomicBool>) -> Speech {
    let pack = |id: &str, kind: &str, requires: Value| {
        json!({
            "id": id, "kind": kind, "version": "1", "title": id, "description": "d",
            "license": "MIT", "source": "example.test", "requires": requires, "variants": [],
        })
    };
    let mut model = pack("kokoro", "speech-model", json!(["rt"]));
    model["speech"] = json!({
        "engine": "kokoro", "sampleRate": 24000, "model": "model.onnx",
        "voicesDir": "voices", "defaultVoice": "af_heart",
        "voices": [{ "id": "af_heart", "label": "Heart", "language": "en-US" }],
    });
    let catalog =
        serde_json::from_value(json!([pack("rt", "runtime", json!([])), model])).expect("catalog");
    let settings: SpeechSettings = serde_json::from_value(json!({
        "enabled": enabled, "engine": { "kind": "local", "pack": "kokoro" },
        "voice": null, "speed": 1,
    }))
    .expect("settings");
    Speech::new(SpeechDependencies {
        settings: Arc::new(move || settings.clone()),
        packs: Arc::new(Installed(catalog)),
        models: Arc::new(Fake(broken)),
        notices: Arc::new(Silent),
        idle_unload: ENGINE_IDLE_UNLOAD,
    })
}

/// The kind and payload of every frame of one reading.
async fn read(speech: &Speech) -> Vec<(u8, Vec<u8>)> {
    let request = serde_json::from_value(json!({ "text": "Hello." })).expect("request");
    let session = speech
        .open(request, &CancellationToken::new())
        .await
        .expect("session");
    let parts: Vec<_> = stream::unfold(Reading::Header(session), next_frames)
        .collect()
        .await;
    let bytes: Vec<u8> = parts
        .into_iter()
        .flat_map(|part| part.expect("bytes").to_vec())
        .collect();
    let mut rest = bytes.as_slice();
    let mut frames = Vec::new();
    while !rest.is_empty() {
        let length = u32::from_le_bytes(rest[1..5].try_into().expect("length")) as usize;
        frames.push((rest[0], rest[5..5 + length].to_vec()));
        rest = &rest[5 + length..];
    }
    frames
}

#[tokio::test]
async fn streams_a_header_a_marked_sentence_and_an_end() {
    let frames = read(&speech(Arc::default())).await;
    let kinds: Vec<u8> = frames.iter().map(|frame| frame.0).collect();
    assert_eq!(kinds, [FRAME_HEADER, FRAME_MARK, FRAME_PCM, FRAME_END]);
    let header: Value = serde_json::from_slice(&frames[0].1).expect("header");
    assert_eq!(header["sampleRate"], 24000);
    assert_eq!(frames[1].1, [0, 0, 0, 0, 6, 0, 0, 0]);
    assert_eq!(frames[2].1, [1, 0, 254, 255]);
}

#[tokio::test]
async fn a_failure_midway_ends_with_an_error_frame() {
    let frames = read(&speech(Arc::new(AtomicBool::new(true)))).await;
    let kinds: Vec<u8> = frames.iter().map(|frame| frame.0).collect();
    assert_eq!(kinds, [FRAME_HEADER, FRAME_ERROR]);
    let error: Value = serde_json::from_slice(&frames[1].1).expect("error");
    assert!(error["code"].is_string());
}

async fn answer(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .expect("body");
    (status, serde_json::from_slice(&body).expect("json"))
}

#[tokio::test]
async fn errors_before_streaming_are_json_answers() {
    let (status, body) = answer(speak(&speech(Arc::default()), br#"{"text":""}"#).await).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "INVALID_REQUEST");
    let off = speech_when(false, Arc::default());
    let (status, body) = answer(speak(&off, br#"{"text":"Hello."}"#).await).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "SPEECH_DISABLED");
}

#[tokio::test]
async fn an_oversized_request_is_refused_and_the_longest_text_is_not() {
    let post = |body: String| {
        let request = axum::http::Request::post("/api/speech/synthesize")
            .body(Body::from(body))
            .expect("request");
        speech_router(Arc::new(speech(Arc::default()))).oneshot(request)
    };
    let longest = format!(r#"{{"text":"{}"}}"#, r"\u0061".repeat(20_000));
    assert_eq!(
        post(longest).await.expect("response").status(),
        StatusCode::OK
    );
    let oversized = " ".repeat(MAX_SPEECH_REQUEST_BYTES + 1);
    let (status, body) = answer(post(oversized).await.expect("response")).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["error"]["code"], "TOO_LARGE");
}

#[tokio::test]
async fn cancelling_the_response_releases_the_reading() {
    let speech = speech(Arc::default());
    let response = speak(&speech, br#"{"text":"One. Two. Three."}"#).await;
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        SPEECH_STREAM_CONTENT_TYPE
    );
    let mut body = response.into_body().into_data_stream();
    body.next().await.expect("header").expect("bytes");
    drop(body);
    let request = serde_json::from_value(json!({ "text": "Next." })).expect("request");
    let session = tokio::time::timeout(
        std::time::Duration::from_secs(1),
        speech.open(request, &CancellationToken::new()),
    )
    .await
    .expect("not held by the dropped reading");
    assert!(session.is_ok());
}

#[test]
fn a_reading_that_fails_midway_is_reported_as_the_old_server_did() {
    let failed = stream_error(&ServiceError::internal("The model failed."));
    assert_eq!(
        failed,
        json!({ "code": "SPEECH_FAILED", "message": "The model failed." })
    );
    let replaced = stream_error(&ServiceError::new(499, "CANCELLED", "Cancelled"));
    assert_eq!(
        replaced,
        json!({ "code": "SPEECH_FAILED", "message": "This operation was aborted" })
    );
}
