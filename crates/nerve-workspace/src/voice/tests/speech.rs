use std::sync::atomic::AtomicUsize;

use nerve_contracts::{PackDefinition, PackInstallStatus};
use serde_json::Value;

use super::*;

#[derive(Default)]
struct Fake {
    loads: AtomicUsize,
    unloads: AtomicUsize,
    fail_load: Mutex<Option<String>>,
    /// When set, each sentence waits for one permit.
    gate: Mutex<Option<Arc<tokio::sync::Semaphore>>>,
    running: AtomicUsize,
    most: AtomicUsize,
    calls: Mutex<Vec<(String, String, f32)>>,
}

impl Fake {
    fn lock_gate(&self) -> Arc<tokio::sync::Semaphore> {
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        *self.gate.lock().expect("gate") = Some(gate.clone());
        gate
    }

    fn texts(&self) -> Vec<String> {
        let calls = self.calls.lock().expect("calls");
        calls.iter().map(|call| call.0.clone()).collect()
    }
}

struct Models(Arc<Fake>);

#[async_trait]
impl SpeechModels for Models {
    fn available(&self) -> bool {
        true
    }

    async fn load(
        &self,
        _files: SpeechFiles,
        _cancel: CancellationToken,
    ) -> Result<Box<dyn SpeechModel>, String> {
        self.0.loads.fetch_add(1, Ordering::SeqCst);
        match self.0.fail_load.lock().expect("fail").clone() {
            Some(message) => Err(message),
            None => Ok(Box::new(Model(self.0.clone()))),
        }
    }
}

struct Model(Arc<Fake>);

#[async_trait]
impl SpeechModel for Model {
    async fn synthesize(
        &self,
        text: String,
        voice: String,
        speed: f32,
        _cancel: CancellationToken,
    ) -> Result<(u32, Vec<i16>), String> {
        let running = self.0.running.fetch_add(1, Ordering::SeqCst) + 1;
        self.0.most.fetch_max(running, Ordering::SeqCst);
        self.0
            .calls
            .lock()
            .expect("calls")
            .push((text, voice, speed));
        let gate = self.0.gate.lock().expect("gate").clone();
        if let Some(gate) = gate {
            gate.acquire().await.expect("permit").forget();
        }
        self.0.running.fetch_sub(1, Ordering::SeqCst);
        Ok((24_000, vec![1, 2]))
    }

    async fn close(&self) {
        self.0.unloads.fetch_add(1, Ordering::SeqCst);
    }
}

struct Packs {
    catalog: Vec<PackDefinition>,
    installed: Mutex<Vec<&'static str>>,
}

impl PackFiles for Packs {
    fn catalog(&self) -> &[PackDefinition] {
        &self.catalog
    }
    fn status(&self, _pack_id: &str) -> PackInstallStatus {
        PackInstallStatus::Installed
    }
    fn directory(&self, pack_id: &str) -> Option<PathBuf> {
        let installed = self.installed.lock().expect("installed");
        installed
            .contains(&pack_id)
            .then(|| PathBuf::from("/packs").join(pack_id))
    }
    fn runtime_library(&self, pack_id: &str) -> Option<PathBuf> {
        Some(self.directory(pack_id)?.join("lib.so"))
    }
}

#[derive(Default)]
struct Published(Mutex<Vec<Value>>);

impl Notices for Published {
    fn publish(&self, _kind: &str, data: Value) {
        self.0
            .lock()
            .expect("published")
            .push(data["status"]["state"].clone());
    }
    fn publish_ephemeral(&self, kind: &str, data: Value) {
        self.publish(kind, data);
    }
}

struct Context {
    speech: Speech,
    fake: Arc<Fake>,
    packs: Arc<Packs>,
    settings: Arc<Mutex<SpeechSettings>>,
    published: Arc<Published>,
}

fn catalog() -> Vec<PackDefinition> {
    let pack = |id: &str, kind: &str, requires: Value| {
        json!({
            "id": id, "kind": kind, "version": "1", "title": id, "description": "d",
            "license": "MIT", "source": "example.test", "requires": requires, "variants": [],
        })
    };
    let mut kokoro = pack("kokoro", "speech-model", json!(["rt"]));
    kokoro["speech"] = json!({
        "engine": "kokoro", "sampleRate": 24000, "model": "model.onnx",
        "voicesDir": "voices", "defaultVoice": "af_heart",
        "voices": [
            { "id": "af_heart", "label": "Heart", "language": "en-US" },
            { "id": "bm_george", "label": "George", "language": "en-GB" },
        ],
    });
    serde_json::from_value(json!([pack("rt", "runtime", json!([])), kokoro])).expect("catalog")
}

fn setup() -> Context {
    let fake = Arc::new(Fake::default());
    let packs = Arc::new(Packs {
        catalog: catalog(),
        installed: Mutex::new(vec!["rt", "kokoro"]),
    });
    let settings = Arc::new(Mutex::new(
        serde_json::from_value::<SpeechSettings>(json!({
            "enabled": true, "engine": { "kind": "local", "pack": "kokoro" },
            "voice": null, "speed": 1,
        }))
        .expect("settings"),
    ));
    let published = Arc::new(Published::default());
    let current = settings.clone();
    let speech = Speech::new(SpeechDependencies {
        settings: Arc::new(move || current.lock().expect("settings").clone()),
        packs: packs.clone(),
        models: Arc::new(Models(fake.clone())),
        notices: published.clone(),
        idle_unload: super::super::ENGINE_IDLE_UNLOAD,
    });
    Context {
        speech,
        fake,
        packs,
        settings,
        published,
    }
}

fn request(text: &str) -> SpeechSynthesizeRequest {
    SpeechSynthesizeRequest {
        text: text.to_owned(),
        voice: None,
        speed: None,
    }
}

async fn open(speech: &Speech, text: &str) -> Result<SpeechSession, ServiceError> {
    speech.open(request(text), &CancellationToken::new()).await
}

async fn drain(mut session: SpeechSession) -> Result<Vec<SpeechChunk>, ServiceError> {
    let mut chunks = Vec::new();
    while let Some(chunk) = session.next().await {
        chunks.push(chunk?);
    }
    Ok(chunks)
}

async fn until(mut ready: impl FnMut() -> bool) {
    while !ready() {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

fn code<T>(result: Result<T, ServiceError>) -> String {
    result.err().expect("error").code.to_string()
}

#[tokio::test]
async fn unavailable_until_on_and_installed() {
    let context = setup();
    context.settings.lock().expect("settings").enabled = false;
    assert_eq!(
        context.speech.status().state,
        SpeechEngineState::Unavailable
    );
    assert_eq!(code(open(&context.speech, "hi").await), "SPEECH_DISABLED");
    context.settings.lock().expect("settings").enabled = true;
    *context.packs.installed.lock().expect("installed") = vec!["kokoro"];
    let reason = context.speech.status().reason.expect("reason");
    assert!(reason.contains("runtime"));
    assert_eq!(
        code(open(&context.speech, "hi").await),
        "SPEECH_UNAVAILABLE"
    );
}

#[tokio::test]
async fn loads_once_streams_with_ranges_and_picks_the_voice() {
    let context = setup();
    let session = open(
        &context.speech,
        "First sentence here.\nSecond sentence here.",
    )
    .await
    .expect("session");
    assert_eq!(session.sample_rate, 24_000);
    let chunks = drain(session).await.expect("chunks");
    let ranges: Vec<_> = chunks.iter().map(|c| (c.start, c.end)).collect();
    assert_eq!(ranges, [(0, 20), (21, 42)]);
    assert_eq!(
        *context.published.0.lock().expect("published"),
        ["loading", "ready"]
    );

    // Opened but never read: a new request stops it and goes ahead.
    let _abandoned = open(&context.speech, "abandoned").await.expect("session");
    let mut next = request("second");
    next.voice = Some("bm_george".to_owned());
    next.speed = Some(1.5);
    let session = context
        .speech
        .open(next, &CancellationToken::new())
        .await
        .expect("session");
    drain(session).await.expect("chunks");
    context.settings.lock().expect("settings").voice = Some("nobody".to_owned());
    drain(open(&context.speech, "third").await.expect("session"))
        .await
        .expect("chunks");
    let calls = context.fake.calls.lock().expect("calls");
    assert_eq!(calls[2], ("second".to_owned(), "bm_george".to_owned(), 1.5));
    assert_eq!(calls[3].1, "af_heart");
    assert_eq!(context.fake.loads.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_new_reading_waits_for_the_sentence_and_replaces_the_old_one() {
    let context = setup();
    let gate = context.fake.lock_gate();
    let mut first = open(&context.speech, "first").await.expect("session");
    let reading = tokio::spawn(async move { first.next().await });
    until(|| context.fake.texts().len() == 1).await;
    let speech = context.speech.clone();
    let second = tokio::spawn(async move { drain(open(&speech, "second").await?).await });
    tokio::time::sleep(Duration::from_millis(5)).await;
    assert!(!second.is_finished());
    gate.add_permits(2);
    let first = reading.await.expect("first").expect("chunk");
    assert_eq!(code(first), "CANCELLED");
    assert_eq!(second.await.expect("second").expect("chunks").len(), 1);
    assert_eq!(context.fake.most.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn a_takeover_that_times_out_keeps_the_running_reading() {
    let context = setup();
    let gate = context.fake.lock_gate();
    let mut first = open(&context.speech, "slow").await.expect("session");
    let reading = tokio::spawn(async move { first.next().await });
    until(|| context.fake.texts().len() == 1).await;
    assert_eq!(code(open(&context.speech, "b").await), "SPEECH_BUSY");
    let speech = context.speech.clone();
    let third = tokio::spawn(async move { drain(open(&speech, "c").await?).await });
    tokio::time::sleep(Duration::from_millis(5)).await;
    assert_eq!(context.fake.texts(), ["slow"]);
    gate.add_permits(2);
    assert!(reading.await.expect("first").expect("chunk").is_err());
    third.await.expect("third").expect("chunks");
    assert_eq!(context.fake.most.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn a_request_dropped_while_it_waits_frees_the_lock() {
    let context = setup();
    let gate = context.fake.lock_gate();
    let mut first = open(&context.speech, "first").await.expect("session");
    let reading = tokio::spawn(async move { first.next().await });
    until(|| context.fake.texts().len() == 1).await;
    // Its client goes away while it waits for the reading it replaces.
    let waiting = tokio::time::timeout(Duration::from_millis(5), open(&context.speech, "gone"));
    assert!(waiting.await.is_err());
    gate.add_permits(1);
    assert!(reading.await.expect("first").expect("chunk").is_err());
    tokio::time::sleep(super::super::ENGINE_IDLE_UNLOAD + Duration::from_secs(1)).await;
    assert_eq!(context.fake.unloads.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn unloads_after_idling_when_turned_off_and_when_its_runtime_goes() {
    let context = setup();
    let session = open(&context.speech, "hi").await.expect("session");
    let unloads = || context.fake.unloads.load(Ordering::SeqCst);
    tokio::time::sleep(super::super::ENGINE_IDLE_UNLOAD * 2).await;
    assert_eq!(unloads(), 0);
    drain(session).await.expect("chunks");
    tokio::time::sleep(super::super::ENGINE_IDLE_UNLOAD + Duration::from_secs(1)).await;
    assert_eq!(unloads(), 1);
    assert_eq!(context.speech.status().state, SpeechEngineState::NotLoaded);

    drain(open(&context.speech, "hi").await.expect("session"))
        .await
        .expect("chunks");
    context.settings.lock().expect("settings").enabled = false;
    context.speech.reconcile().await;
    assert_eq!(unloads(), 2);

    context.settings.lock().expect("settings").enabled = true;
    let session = open(&context.speech, "long").await.expect("session");
    context.speech.release_pack("rt").await;
    assert_eq!(unloads(), 3);
    assert_eq!(code(drain(session).await), "CANCELLED");
}

#[tokio::test]
async fn a_failed_load_is_reported_and_retried() {
    let context = setup();
    *context.fake.fail_load.lock().expect("fail") = Some("bad library".to_owned());
    assert_eq!(
        code(open(&context.speech, "hi").await),
        "SPEECH_UNAVAILABLE"
    );
    let status = context.speech.status();
    assert_eq!(status.state, SpeechEngineState::Failed);
    assert!(status.reason.expect("reason").contains("bad library"));
    *context.fake.fail_load.lock().expect("fail") = None;
    drain(open(&context.speech, "hi").await.expect("session"))
        .await
        .expect("chunks");
    assert_eq!(context.speech.status().state, SpeechEngineState::Ready);
}

#[tokio::test]
async fn concurrent_opens_load_once_and_an_aborted_request_loads_nothing() {
    let context = setup();
    let aborted = CancellationToken::new();
    aborted.cancel();
    let result = context.speech.open(request("hi"), &aborted).await;
    assert_eq!(code(result), "CANCELLED");
    assert_eq!(context.fake.loads.load(Ordering::SeqCst), 0);

    let read = |text: &'static str| {
        let speech = context.speech.clone();
        async move { drain(open(&speech, text).await?).await }
    };
    let (first, second, third) = tokio::join!(read("t1"), read("t2"), read("t3"));
    assert!(first.is_err() && second.is_err());
    assert_eq!(third.expect("newest wins").len(), 1);
    assert_eq!(context.fake.loads.load(Ordering::SeqCst), 1);
    assert_eq!(context.fake.most.load(Ordering::SeqCst), 1);
}
