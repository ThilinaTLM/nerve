use flate2::{Compression, write::GzEncoder};
use nerve_contracts::{ActivityStatus, PackKind};
use std::io::Write;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;
use crate::activity::Activities;
use crate::ports::Notices;

const LIBRARY: &[u8] = b"shared-library";
const MODEL: &[u8] = b"model-weights-0123456789";
const VOICE: &[u8] = b"voice-bytes";
const OTHER: &[u8] = b"other-pack-bytes";

/// How the server answers the next request for one path; after that it serves normally.
#[derive(Clone, Copy)]
enum Fault {
    /// Other bytes of the same length, every time.
    Tampered,
    /// Half the body, then the connection closes.
    Drop,
    /// No answer at all.
    Hang,
}

type Requests = Arc<Mutex<Vec<(String, Option<usize>)>>>;

#[derive(Clone, Default)]
struct Server {
    base: String,
    bodies: Arc<HashMap<String, Vec<u8>>>,
    faults: Arc<Mutex<HashMap<String, Fault>>>,
    requests: Requests,
}

impl Server {
    async fn start(archive: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let server = Self {
            base: format!("http://{}", listener.local_addr().expect("address")),
            bodies: Arc::new(HashMap::from([
                ("/rt.tgz".to_owned(), archive),
                ("/model.onnx".to_owned(), MODEL.to_vec()),
                ("/a.bin".to_owned(), VOICE.to_vec()),
                ("/o.bin".to_owned(), OTHER.to_vec()),
            ])),
            ..Default::default()
        };
        let accepting = server.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let server = accepting.clone();
                tokio::spawn(async move { server.answer(stream).await });
            }
        });
        server
    }

    async fn answer(&self, mut stream: tokio::net::TcpStream) {
        let mut head = Vec::new();
        let mut buffer = [0; 1024];
        while !head.windows(4).any(|window| window == b"\r\n\r\n") {
            match stream.read(&mut buffer).await {
                Ok(0) | Err(_) => return,
                Ok(read) => head.extend_from_slice(&buffer[..read]),
            }
        }
        let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
        let path = head
            .split_whitespace()
            .nth(1)
            .unwrap_or_default()
            .to_owned();
        let range: Option<usize> = head
            .lines()
            .find_map(|line| line.strip_prefix("range: bytes="))
            .and_then(|value| value.trim_end_matches('-').parse().ok());
        self.requests
            .lock()
            .expect("requests")
            .push((path.clone(), range));
        let fault = {
            let mut faults = self.faults.lock().expect("faults");
            match faults.get(&path) {
                Some(Fault::Tampered) => Some(Fault::Tampered),
                _ => faults.remove(&path),
            }
        };
        let Some(body) = self.bodies.get(&path) else {
            let _ = stream
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                )
                .await;
            return;
        };
        let mut body = body[range.unwrap_or(0)..].to_vec();
        let status = if range.is_some() {
            "206 Partial Content"
        } else {
            "200 OK"
        };
        let header = format!(
            "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        );
        match fault {
            Some(Fault::Hang) => std::future::pending::<()>().await,
            Some(Fault::Tampered) => body.fill(b'x'),
            Some(Fault::Drop) => body.truncate(10),
            None => {}
        }
        let _ = stream.write_all(header.as_bytes()).await;
        let _ = stream.write_all(&body).await;
        let _ = stream.shutdown().await;
    }

    fn fault(&self, path: &str, fault: Fault) {
        self.faults
            .lock()
            .expect("faults")
            .insert(path.to_owned(), fault);
    }

    fn requests(&self, path: &str) -> Vec<Option<usize>> {
        let requests = self.requests.lock().expect("requests");
        requests
            .iter()
            .filter(|(requested, _)| requested == path)
            .map(|(_, range)| *range)
            .collect()
    }
}

fn archive() -> Vec<u8> {
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
    let mut header = tar::Header::new_gnu();
    header.set_size(LIBRARY.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder
        .append_data(&mut header, "pkg/lib.so", LIBRARY)
        .expect("entry");
    let mut encoder = builder.into_inner().expect("tar");
    encoder.flush().expect("flush");
    encoder.finish().expect("gzip")
}

fn sha(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn catalog(base: &str, archive: &[u8]) -> Vec<PackDefinition> {
    let file = |path: &str, url: &str, data: &[u8]| json!({ "path": path, "url": format!("{base}{url}"), "sha256": sha(data), "size": data.len() });
    let pack =
        |id: &str, kind: &str, version: &str, requires: Value, platform: &str, files: Value| {
            json!({
                "id": id, "kind": kind, "version": version, "title": id, "description": "d",
                "license": "MIT", "source": "example.test", "requires": requires,
                "variants": [{ "platform": platform, "files": files }],
            })
        };
    let mut library = file("lib.so", "/rt.tgz", archive);
    library["extract"] = json!({ "format": "tgz", "entry": "pkg/lib.so" });
    let mut runtime = pack(
        "rt",
        "runtime",
        "1.0",
        json!([]),
        "linux-x64",
        json!([library]),
    );
    runtime["variants"][0]["library"] = json!("lib.so");
    let model = pack(
        "model",
        "speech-model",
        "2.0",
        json!(["rt"]),
        "any",
        json!([
            file("model.onnx", "/model.onnx", MODEL),
            file("voices/a.bin", "/a.bin", VOICE)
        ]),
    );
    let other = pack(
        "other",
        "runtime",
        "1.0",
        json!([]),
        "any",
        json!([file("o.bin", "/o.bin", OTHER)]),
    );
    serde_json::from_value(json!([runtime, model, other])).expect("catalog")
}

#[derive(Default)]
struct Listener {
    changes: Mutex<Vec<PackState>>,
    removed: Mutex<Vec<String>>,
}

#[async_trait]
impl PackListener for Listener {
    fn changed(&self, _packs: &Packs, state: PackState) {
        self.changes.lock().expect("changes").push(state);
    }

    async fn before_remove(&self, pack_id: &str) -> Result<(), ServiceError> {
        self.removed
            .lock()
            .expect("removed")
            .push(pack_id.to_owned());
        Ok(())
    }
}

struct Context {
    packs: Packs,
    server: Server,
    listener: Arc<Listener>,
    root: PathBuf,
    _dir: tempfile::TempDir,
}

impl Context {
    fn options(&self) -> PacksOptions {
        options(&self.root, &self.server)
    }
}

fn options(root: &Path, server: &Server) -> PacksOptions {
    PacksOptions {
        catalog: catalog(&server.base, &server.bodies["/rt.tgz"]),
        platform: "linux-x64".to_owned(),
        progress_interval: Duration::ZERO,
        retry_delay: Duration::ZERO,
        ..PacksOptions::new(root.to_owned())
    }
}

async fn setup_with(change: impl FnOnce(&mut PacksOptions)) -> Context {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().join("packs");
    let server = Server::start(archive()).await;
    let mut options = options(&root, &server);
    change(&mut options);
    let packs = Packs::new(options);
    let listener = Arc::new(Listener::default());
    packs.listen(listener.clone());
    Context {
        packs,
        server,
        listener,
        root,
        _dir: dir,
    }
}

async fn setup() -> Context {
    setup_with(|_| {}).await
}

async fn until(mut ready: impl FnMut() -> bool) {
    let waiting = async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), waiting)
        .await
        .expect("condition not met");
}

fn status(packs: &Packs, id: &str) -> PackInstallStatus {
    packs.get(id).expect("pack").status
}

async fn finished(packs: &Packs, id: &str) -> PackState {
    until(|| status(packs, id) != PackInstallStatus::Downloading).await;
    packs.get(id).expect("pack")
}

async fn install(packs: &Packs, id: &str) -> PackState {
    packs.install(id).expect("install");
    finished(packs, id).await
}

fn code<T: std::fmt::Debug>(result: Result<T, ServiceError>) -> String {
    result.expect_err("error").code.to_string()
}

fn write(path: PathBuf, data: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
    std::fs::write(path, data).expect("file");
}

#[tokio::test]
async fn scan_keeps_valid_packs_and_removes_broken_folders() {
    let context = setup().await;
    install(&context.packs, "other").await;
    let root = &context.root;
    std::fs::create_dir_all(root.join(".staging-model-2.0")).expect("staging");
    write(root.join("rt/1.0/lib.so"), b"x");
    write(root.join("model/2.0/pack.json"), b"{");

    let again = Packs::new(context.options());
    again.scan().await;
    let other = again.get("other").expect("other");
    assert_eq!(other.status, PackInstallStatus::Installed);
    assert_eq!(other.disk_bytes, Some(OTHER.len() as u64));
    assert_eq!(status(&again, "rt"), PackInstallStatus::NotInstalled);
    assert_eq!(status(&again, "model"), PackInstallStatus::NotInstalled);
    assert!(!root.join("rt/1.0").exists());
    assert!(!root.join("model/2.0").exists());
    assert!(!root.join(".staging-model-2.0").exists());
}

#[tokio::test]
async fn installing_a_model_installs_its_runtime_first() {
    let context = setup().await;
    let packs = &context.packs;
    std::fs::create_dir_all(context.root.join("model/1.0")).expect("old version");
    let started = packs.install("model").expect("install");
    assert_eq!(started.status, PackInstallStatus::Downloading);
    assert_eq!(status(packs, "rt"), PackInstallStatus::Downloading);
    let total = started.total_download_bytes;
    let state = finished(packs, "model").await;

    assert_eq!(state.status, PackInstallStatus::Installed);
    assert_eq!(status(packs, "rt"), PackInstallStatus::Installed);
    let paths: Vec<String> = context
        .server
        .requests
        .lock()
        .expect("requests")
        .iter()
        .map(|(path, _)| path.clone())
        .collect();
    assert_eq!(paths, ["/rt.tgz", "/model.onnx", "/a.bin"]);
    let directory = PackFiles::directory(packs, "model").expect("installed");
    assert_eq!(directory, context.root.join("model/2.0"));
    assert_eq!(
        std::fs::read(directory.join("voices/a.bin")).expect("voice"),
        VOICE
    );
    let runtime = PackFiles::directory(packs, "rt").expect("runtime");
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(runtime.join("pack.json")).expect("manifest"))
            .expect("json");
    assert_eq!(manifest["files"][0]["sha256"], sha(LIBRARY));
    assert_eq!(packs.runtime_library("rt"), Some(runtime.join("lib.so")));
    assert!(!context.root.join("model/1.0").exists());
    assert!(!context.root.join(".staging-model-2.0").exists());

    until(|| {
        let changes = context.listener.changes.lock().expect("changes");
        changes
            .last()
            .is_some_and(|c| c.status == PackInstallStatus::Installed)
    })
    .await;
    let changes = context.listener.changes.lock().expect("changes");
    let progress = changes
        .iter()
        .filter(|c| c.id == "model" && c.status == PackInstallStatus::Downloading);
    let mut seen = 0;
    for change in progress {
        seen += 1;
        assert_eq!(change.total_download_bytes, total);
        assert!(change.received_bytes.unwrap_or(0) <= total);
    }
    assert!(seen > 0);
}

#[tokio::test]
async fn a_hash_mismatch_fails_the_install() {
    let context = setup().await;
    context.server.fault("/model.onnx", Fault::Tampered);
    let state = install(&context.packs, "model").await;
    assert_eq!(state.status, PackInstallStatus::Failed);
    assert!(state.error.expect("error").contains("failed verification"));
    assert!(!context.root.join("model").exists());
    // The runtime finished before the failure and stays installed.
    assert_eq!(status(&context.packs, "rt"), PackInstallStatus::Installed);
}

#[tokio::test]
async fn a_dropped_or_stalled_download_resumes() {
    let context = setup_with(|o| o.stall_timeout = Duration::from_millis(200)).await;
    context.server.fault("/model.onnx", Fault::Drop);
    context.server.fault("/a.bin", Fault::Hang);
    let state = install(&context.packs, "model").await;
    assert_eq!(state.status, PackInstallStatus::Installed);
    assert_eq!(context.server.requests("/model.onnx"), [None, Some(10)]);
    assert_eq!(context.server.requests("/a.bin").len(), 2);
    let directory = PackFiles::directory(&context.packs, "model").expect("installed");
    assert_eq!(
        std::fs::read(directory.join("model.onnx")).expect("model"),
        MODEL
    );
}

#[tokio::test]
async fn cancel_removes_staging_and_allows_a_retry() {
    let context = setup().await;
    let packs = &context.packs;
    context.server.fault("/o.bin", Fault::Hang);
    packs.install("other").expect("install");
    assert_eq!(code(packs.install("model")), "PACK_INSTALL_BUSY");
    assert_eq!(
        packs.install("other").expect("same").status,
        PackInstallStatus::Downloading
    );
    until(|| !context.server.requests("/o.bin").is_empty()).await;
    packs.cancel("other").expect("cancel");
    let state = finished(packs, "other").await;
    assert_eq!(state.status, PackInstallStatus::NotInstalled);
    assert!(!context.root.join(".staging-other-1.0").exists());
    assert_eq!(
        install(packs, "other").await.status,
        PackInstallStatus::Installed
    );
}

#[tokio::test]
async fn a_partial_download_resumes_with_a_range_request() {
    let context = setup().await;
    write(
        context.root.join(".staging-other-1.0/o.bin.part"),
        &OTHER[..5],
    );
    let state = install(&context.packs, "other").await;
    assert_eq!(state.status, PackInstallStatus::Installed);
    assert_eq!(context.server.requests("/o.bin"), [Some(5)]);
}

#[tokio::test]
async fn remove_releases_the_engine_and_refuses_required_packs() {
    let context = setup().await;
    let packs = &context.packs;
    install(packs, "model").await;
    assert_eq!(code(packs.remove("rt").await), "PACK_REQUIRED");
    let state = packs.remove("model").await.expect("removed");
    assert_eq!(state.status, PackInstallStatus::NotInstalled);
    assert_eq!(
        *context.listener.removed.lock().expect("removed"),
        ["model"]
    );
    assert!(!context.root.join("model").exists());
    let state = packs.remove("rt").await.expect("removed");
    assert_eq!(state.status, PackInstallStatus::NotInstalled);
}

#[tokio::test]
async fn remove_refuses_a_pack_that_a_download_needs() {
    let context = setup().await;
    let packs = &context.packs;
    install(packs, "rt").await;
    context.server.fault("/model.onnx", Fault::Hang);
    packs.install("model").expect("install");
    assert_eq!(code(packs.remove("rt").await), "PACK_INSTALL_BUSY");
    packs.cancel("model").expect("cancel");
    finished(packs, "model").await;
}

#[tokio::test]
async fn a_platform_without_a_variant_is_unsupported() {
    let context = setup_with(|o| o.platform = "win32-arm64".to_owned()).await;
    assert_eq!(status(&context.packs, "rt"), PackInstallStatus::Unsupported);
    assert_eq!(code(context.packs.install("model")), "PACK_UNSUPPORTED");
}

struct Silent;

impl Notices for Silent {
    fn publish(&self, _kind: &str, _data: Value) {}
    fn publish_ephemeral(&self, _kind: &str, _data: Value) {}
}

#[tokio::test]
async fn model_downloads_show_in_the_activity_inbox() {
    let context = setup().await;
    let packs = &context.packs;
    let activities = Activities::new(Arc::new(Silent));
    let producer = PackActivity::new(activities.clone());
    let pack = |status| PackState {
        status,
        received_bytes: Some(40_000_000),
        total_download_bytes: 130_000_000,
        ..packs.get("model").expect("model")
    };
    let latest = || activities.list().into_iter().next().expect("activity");

    producer.report(
        packs,
        &PackState {
            kind: PackKind::Runtime,
            ..pack(PackInstallStatus::Downloading)
        },
    );
    assert!(activities.list().is_empty());

    producer.report(packs, &pack(PackInstallStatus::Downloading));
    let running = latest();
    assert_eq!(running.title, "Download model");
    assert_eq!(running.status, ActivityStatus::Running);
    assert_eq!(running.settings_page.as_deref(), Some("read-aloud"));
    assert_eq!(running.message.as_deref(), Some("40 MB of 130 MB"));
    assert!(running.actions.cancel);
    producer.report(packs, &pack(PackInstallStatus::Installed));
    assert_eq!(latest().status, ActivityStatus::Succeeded);

    producer.report(packs, &pack(PackInstallStatus::Downloading));
    producer.report(packs, &pack(PackInstallStatus::NotInstalled));
    assert_eq!(latest().status, ActivityStatus::Cancelled);

    producer.report(packs, &pack(PackInstallStatus::Downloading));
    producer.report(packs, &pack(PackInstallStatus::Failed));
    let failed = latest();
    assert_eq!(failed.status, ActivityStatus::Failed);
    assert!(failed.actions.retry);
}

/// Reports to the inbox, as the server wires it.
struct Forward(PackActivity);

#[async_trait]
impl PackListener for Forward {
    fn changed(&self, packs: &Packs, state: PackState) {
        self.0.report(packs, &state);
    }
    async fn before_remove(&self, _pack_id: &str) -> Result<(), ServiceError> {
        Ok(())
    }
}

#[tokio::test]
async fn a_failed_download_can_be_retried_from_the_inbox() {
    let dir = tempfile::tempdir().expect("temp dir");
    let server = Server::start(archive()).await;
    let packs = Packs::new(options(&dir.path().join("packs"), &server));
    let activities = Activities::new(Arc::new(Silent));
    packs.listen(Arc::new(Forward(PackActivity::new(activities.clone()))));
    server.fault("/model.onnx", Fault::Tampered);
    install(&packs, "model").await;
    let latest = || activities.list().into_iter().next().expect("activity");
    until(|| latest().status == ActivityStatus::Failed).await;
    server.faults.lock().expect("faults").clear();

    assert!(activities.retry(&latest().id).await.accepted);
    finished(&packs, "model").await;
    until(|| latest().status == ActivityStatus::Succeeded).await;
}
