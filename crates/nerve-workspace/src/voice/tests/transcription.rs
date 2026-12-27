use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde_json::json;
use tokio::sync::Semaphore;

use super::*;

const V3: &str = "parakeet-tdt-0.6b-v3";
const SMALL: &str = "parakeet-tdt-110m-en";

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn catalog() -> Vec<PackDefinition> {
    let base = |id: &str, kind: &str, requires: &[&str]| {
        json!({
            "id": id, "kind": kind, "version": "1", "title": id, "description": "",
            "license": "", "source": "", "requires": requires, "variants": [],
        })
    };
    let model = |id: &str| {
        let mut pack = base(id, "transcription-model", &["rt"]);
        pack["transcription"] = json!({
            "engine": "parakeet-tdt",
            "files": {
                "encoder": "enc.onnx", "decoderJoint": "dec.onnx",
                "preprocessor": "pre.onnx", "vocab": "vocab.txt",
            },
            "languages": ["en"],
        });
        pack
    };
    [base("rt", "runtime", &[]), model(V3), model(SMALL)]
        .into_iter()
        .map(|pack| serde_json::from_value(pack).expect("pack"))
        .collect()
}

struct Packs {
    catalog: Vec<PackDefinition>,
    status: Mutex<HashMap<String, PackInstallStatus>>,
}

impl PackFiles for Packs {
    fn catalog(&self) -> &[PackDefinition] {
        &self.catalog
    }
    fn status(&self, pack_id: &str) -> PackInstallStatus {
        lock(&self.status)
            .get(pack_id)
            .copied()
            .unwrap_or(PackInstallStatus::NotInstalled)
    }
    fn directory(&self, pack_id: &str) -> Option<PathBuf> {
        Some(PathBuf::from(format!("/packs/{pack_id}")))
    }
    fn runtime_library(&self, pack_id: &str) -> Option<PathBuf> {
        Some(PathBuf::from(format!("/packs/{pack_id}/lib.so")))
    }
}

struct Models {
    native: AtomicBool,
    loads: AtomicUsize,
    closes: Arc<AtomicUsize>,
    created: Mutex<Vec<LocalFiles>>,
    fail_load: AtomicBool,
    text: Arc<Mutex<String>>,
    /// Permits to finish a transcription.
    gate: Arc<Semaphore>,
}

struct Model {
    closes: Arc<AtomicUsize>,
    text: Arc<Mutex<String>>,
    gate: Arc<Semaphore>,
}

#[async_trait]
impl LocalModels for Models {
    fn available(&self) -> bool {
        self.native.load(Ordering::SeqCst)
    }
    async fn load(
        &self,
        files: LocalFiles,
        _cancel: CancellationToken,
    ) -> Result<Box<dyn LocalModel>, String> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        if self.fail_load.load(Ordering::SeqCst) {
            return Err("bad model".to_owned());
        }
        lock(&self.created).push(files);
        Ok(Box::new(Model {
            closes: self.closes.clone(),
            text: self.text.clone(),
            gate: self.gate.clone(),
        }))
    }
}

#[async_trait]
impl LocalModel for Model {
    async fn transcribe(
        &self,
        _samples: Vec<i16>,
        cancel: CancellationToken,
    ) -> Result<String, String> {
        tokio::select! {
            permit = self.gate.acquire() => permit.map_err(|_| "closed")?.forget(),
            () = cancel.cancelled() => return Err("cancelled".to_owned()),
        }
        Ok(lock(&self.text).clone())
    }
    async fn close(&self) {
        self.closes.fetch_add(1, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct Account {
    connected: AtomicBool,
    requests: Mutex<Vec<ChatGptRequest>>,
    reply: Mutex<Option<(u16, String)>>,
}

#[async_trait]
impl ChatGpt for Account {
    async fn connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }
    async fn access_token(&self) -> Result<Option<String>, ServiceError> {
        let claims = r#"{"https://api.openai.com/auth":{"chatgpt_account_id":"acc"}}"#;
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims);
        Ok(Some(format!("h.{payload}.s")))
    }
    async fn send(
        &self,
        request: ChatGptRequest,
        _cancel: CancellationToken,
    ) -> Result<ChatGptResponse, ServiceError> {
        lock(&self.requests).push(request);
        let (status, body) = lock(&self.reply)
            .clone()
            .unwrap_or((200, r#"{"text":" from chatgpt "}"#.to_owned()));
        Ok(ChatGptResponse {
            status,
            status_text: "Bad".to_owned(),
            body,
        })
    }
}

#[derive(Default)]
struct Recorded(Mutex<Vec<DictationClip>>);

impl ClipRecorder for Recorded {
    fn record(&self, clip: DictationClip) {
        lock(&self.0).push(clip);
    }
}

#[derive(Default)]
struct Published(Mutex<Vec<serde_json::Value>>);

impl Notices for Published {
    fn publish(&self, _kind: &str, data: Value) {
        lock(&self.0).push(data);
    }
    fn publish_ephemeral(&self, kind: &str, data: Value) {
        self.publish(kind, data);
    }
}

struct Context {
    service: Transcription,
    settings: Arc<Mutex<TranscriptionSettings>>,
    packs: Arc<Packs>,
    models: Arc<Models>,
    account: Arc<Account>,
    clips: Arc<Recorded>,
    published: Arc<Published>,
}

fn setup() -> Context {
    let settings = Arc::new(Mutex::new(TranscriptionSettings {
        enabled: true,
        model: None,
        languages: vec!["en".to_owned()],
        vocabulary: vec!["NerveKit".to_owned()],
    }));
    let status = ["rt", V3].map(|id| (id.to_owned(), PackInstallStatus::Installed));
    let packs = Arc::new(Packs {
        catalog: catalog(),
        status: Mutex::new(status.into()),
    });
    let models = Arc::new(Models {
        native: AtomicBool::new(true),
        loads: AtomicUsize::new(0),
        closes: Arc::default(),
        created: Mutex::default(),
        fail_load: AtomicBool::new(false),
        text: Arc::new(Mutex::new("hello nerve kit".to_owned())),
        gate: Arc::new(Semaphore::new(100)),
    });
    let account = Arc::new(Account::default());
    let clips = Arc::new(Recorded::default());
    let published = Arc::new(Published::default());
    let current = settings.clone();
    let service = Transcription::new(TranscriptionDependencies {
        settings: Arc::new(move || lock(&current).clone()),
        packs: packs.clone(),
        chatgpt: account.clone(),
        local: models.clone(),
        notices: published.clone(),
        clips: Some(clips.clone()),
        idle_unload: Duration::from_secs(300),
    });
    Context {
        service,
        settings,
        packs,
        models,
        account,
        clips,
        published,
    }
}

impl Context {
    fn set(&self, pack: &str, status: PackInstallStatus) {
        lock(&self.packs.status).insert(pack.to_owned(), status);
    }
    fn model(&self, model: Option<serde_json::Value>) {
        lock(&self.settings).model =
            model.map(|model| serde_json::from_value(model).expect("selection"));
    }
    async fn clip(&self) -> Result<String, ServiceError> {
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        wav.extend(16_000_u32.to_le_bytes());
        wav.extend(32_000_u32.to_le_bytes());
        wav.extend(b"\x02\0\x10\0data\x04\0\0\0\x01\0\x02\0");
        self.service
            .transcribe(wav, "audio/wav", None, CancellationToken::new())
            .await
            .map(|response| response.text)
    }
    async fn code(&self) -> String {
        self.clip()
            .await
            .err()
            .map(|error| error.code)
            .unwrap_or_default()
    }
    async fn reason(&self) -> Value {
        let state = json!(self.service.dictation().await);
        state.get("reason").cloned().unwrap_or(json!("ready"))
    }
}

async fn settle() {
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn automatic_prefers_chatgpt_then_installed_then_offered() {
    let ctx = setup();
    let model = async || json!(ctx.service.dictation().await)["model"].clone();
    ctx.account.connected.store(true, Ordering::SeqCst);
    assert_eq!(
        model().await,
        json!({"provider":"chatgpt","id":"gpt-4o-transcribe"})
    );
    ctx.account.connected.store(false, Ordering::SeqCst);
    assert_eq!(model().await["pack"], V3);
    ctx.set(V3, PackInstallStatus::NotInstalled);
    ctx.set(SMALL, PackInstallStatus::Installed);
    assert_eq!(model().await["pack"], SMALL);
    ctx.set(SMALL, PackInstallStatus::NotInstalled);
    assert_eq!(model().await["pack"], V3);
    ctx.set(V3, PackInstallStatus::Unsupported);
    assert_eq!(model().await["pack"], SMALL);
}

#[tokio::test]
async fn says_why_dictation_is_not_ready() {
    let ctx = setup();
    assert_eq!(ctx.reason().await, "ready");
    ctx.set(V3, PackInstallStatus::NotInstalled);
    assert_eq!(ctx.reason().await, "model_not_installed");
    assert_eq!(ctx.code().await, "DICTATION_NOT_READY");
    ctx.set(V3, PackInstallStatus::Downloading);
    assert_eq!(ctx.reason().await, "model_downloading");
    ctx.set(V3, PackInstallStatus::Unsupported);
    ctx.set(SMALL, PackInstallStatus::Unsupported);
    assert_eq!(ctx.reason().await, "unsupported_platform");
    ctx.set(V3, PackInstallStatus::Installed);
    ctx.models.native.store(false, Ordering::SeqCst);
    assert_eq!(ctx.reason().await, "unsupported_platform");
    ctx.models.native.store(true, Ordering::SeqCst);
    ctx.model(Some(json!({"provider":"local","pack":"rt"})));
    assert_eq!(ctx.reason().await, "model_not_installed");
    ctx.model(Some(
        json!({"provider":"chatgpt","id":"gpt-4o-mini-transcribe"}),
    ));
    assert_eq!(ctx.reason().await, "chatgpt_not_connected");
    lock(&ctx.settings).enabled = false;
    assert_eq!(ctx.reason().await, "off");
    assert_eq!(ctx.code().await, "DICTATION_DISABLED");
}

#[tokio::test]
async fn sends_chatgpt_the_clip_and_fields_without_loading_a_model() {
    let ctx = setup();
    ctx.account.connected.store(true, Ordering::SeqCst);
    ctx.model(Some(json!({"provider":"chatgpt","id":"gpt-transcribe"})));
    assert_eq!(ctx.clip().await.expect("text"), "from chatgpt");
    {
        let requests = lock(&ctx.account.requests);
        let fields: Vec<_> = requests[0]
            .fields
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        assert_eq!(
            fields,
            [
                "duration_ms=1",
                "model=gpt-transcribe",
                "languages[]=en",
                "keywords[]=NerveKit"
            ]
        );
        assert_eq!(requests[0].account_id, "acc");
        assert_eq!(requests[0].file_name, "whisper.wav");
    }
    assert_eq!(ctx.models.loads.load(Ordering::SeqCst), 0);
    *lock(&ctx.account.reply) = Some((403, String::new()));
    let error = ctx.clip().await.expect_err("refused");
    assert_eq!(
        (error.status, error.code.as_str()),
        (403, "TRANSCRIPTION_FAILED")
    );
    assert_eq!(error.message, "ChatGPT transcription failed (403): Bad");
}

#[tokio::test(start_paused = true)]
async fn a_local_model_loads_once_and_unloads_when_idle() {
    let ctx = setup();
    assert_eq!(ctx.clip().await.expect("text"), "hello NerveKit");
    ctx.clip().await.expect("again");
    assert_eq!(ctx.models.loads.load(Ordering::SeqCst), 1);
    assert_eq!(
        lock(&ctx.models.created)[0].encoder,
        PathBuf::from(format!("/packs/{V3}/enc.onnx"))
    );
    settle().await;
    let state = async || ctx.service.status().await.engine.state;
    assert_eq!(state().await, TranscriptionEngineState::Ready);
    tokio::time::sleep(Duration::from_secs(301)).await;
    settle().await;
    assert_eq!(ctx.models.closes.load(Ordering::SeqCst), 1);
    assert_eq!(state().await, TranscriptionEngineState::Idle);
}

#[tokio::test]
async fn a_second_clip_while_one_runs_is_busy() {
    let ctx = setup();
    let held = ctx.models.gate.acquire_many(100).await.expect("gate");
    let (first, ()) = tokio::join!(ctx.clip(), async {
        settle().await;
        let error = ctx.clip().await.expect_err("busy");
        assert_eq!(
            (error.code.as_str(), error.retryable),
            ("DICTATION_BUSY", Some(true))
        );
        drop(held);
    });
    first.expect("first");
    ctx.clip().await.expect("next");
}

#[tokio::test]
async fn a_failed_load_is_reported_and_retried() {
    let ctx = setup();
    ctx.models.fail_load.store(true, Ordering::SeqCst);
    assert_eq!(ctx.code().await, "DICTATION_ENGINE_FAILED");
    let engine = ctx.service.status().await.engine;
    assert_eq!(engine.state, TranscriptionEngineState::Failed);
    assert!(engine.reason.expect("reason").contains("bad model"));
    ctx.models.fail_load.store(false, Ordering::SeqCst);
    ctx.clip().await.expect("retry");
    assert_eq!(ctx.models.loads.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn changes_of_setting_or_pack_unload_the_engine() {
    let ctx = setup();
    let closes = || ctx.models.closes.load(Ordering::SeqCst);
    ctx.clip().await.expect("clip");
    lock(&ctx.settings).enabled = false;
    ctx.service.reconcile().await;
    assert_eq!(closes(), 1);
    lock(&ctx.settings).enabled = true;
    ctx.clip().await.expect("clip");
    ctx.model(Some(json!({"provider":"chatgpt","id":"gpt-4o-transcribe"})));
    ctx.service.reconcile().await;
    assert_eq!(closes(), 2);
    ctx.model(None);
    ctx.clip().await.expect("clip");
    ctx.service.release_pack("rt").await;
    assert_eq!(closes(), 3);
}

#[tokio::test]
async fn publishes_only_changes() {
    let ctx = setup();
    ctx.clip().await.expect("clip");
    ctx.service.reconcile().await;
    settle().await;
    ctx.service.reconcile().await;
    ctx.set(V3, PackInstallStatus::Downloading);
    ctx.service.reconcile().await;
    settle().await;
    let published = lock(&ctx.published.0).clone();
    for pair in published.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
    let last = published.last().expect("published");
    assert_eq!(last["dictation"]["reason"], "model_downloading");
}

#[tokio::test]
async fn records_each_settled_clip() {
    let ctx = setup();
    ctx.clip().await.expect("clip");
    lock(&ctx.models.text).clear();
    assert_eq!(ctx.code().await, "EMPTY_TRANSCRIPTION");
    ctx.account.connected.store(true, Ordering::SeqCst);
    ctx.clip().await.expect("chatgpt");
    let clips = lock(&ctx.clips.0);
    assert_eq!(clips[0].raw_text.as_deref(), Some("hello nerve kit"));
    assert_eq!(clips[0].text.as_deref(), Some("hello NerveKit"));
    assert_eq!((clips[0].provider, clips[0].model.as_str()), ("local", V3));
    assert_eq!(clips[1].error.as_deref(), Some("EMPTY_TRANSCRIPTION"));
    assert_eq!(clips[1].text, None);
    assert_eq!(clips[2].raw_text.as_deref(), Some("from chatgpt"));
}

#[test]
fn checks_uploads_and_wav_layouts() {
    let check = |data: &[u8], mime: &str, ms: Option<f64>| {
        audio::validate(data.to_vec(), mime, ms).map_err(|error| error.code)
    };
    assert_eq!(check(b"", "audio/wav", None), Err("EMPTY_AUDIO".to_owned()));
    assert_eq!(
        check(b"x", "video/mp4", None),
        Err("UNSUPPORTED_AUDIO_TYPE".to_owned())
    );
    assert_eq!(
        check(b"x", "audio/webm", Some(9.0 * 60_000.0)),
        Err("AUDIO_DURATION_TOO_LONG".to_owned())
    );
    let ok = check(b"x", " Audio/X-M4A; codecs=a", None).expect("m4a");
    assert_eq!((ok.mime_type, ok.duration_ms), ("audio/mp4", 1.0));
    assert!(audio::parse_wav_pcm16(b"abc").is_err());
}
