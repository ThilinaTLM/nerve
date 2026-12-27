//! The real sidecar bundle and a fake token server, for the tests that need both.

use crate::sidecar::{SidecarConfig, Timeouts};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A configuration running the bundle built from the checkout into the returned directory.
pub(crate) fn real_sidecar() -> (tempfile::TempDir, SidecarConfig) {
    let out = tempfile::tempdir().unwrap();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let built = std::process::Command::new("node")
        .arg(format!("{root}/crates/nerve-pi/sidecar/build.mjs"))
        .arg(out.path())
        .status()
        .unwrap();
    assert!(built.success(), "building the sidecar needs `pnpm install`");
    let manifest = std::fs::read_to_string(format!("{root}/package.json")).unwrap();
    let manifest: Value = serde_json::from_str(&manifest).unwrap();
    let config = SidecarConfig {
        node: "node".into(),
        script: out.path().join("main.js"),
        env: Vec::new(),
        version: manifest["version"].as_str().unwrap().to_owned(),
        dev_bench: false,
        test_providers: false,
        oauth_refresh: true,
        timeouts: Timeouts::default(),
    };
    (out, config)
}

/// A configuration running `fake-sidecar.mjs`.
pub(crate) fn fake_sidecar() -> SidecarConfig {
    SidecarConfig {
        node: "node".into(),
        script: concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/sidecar/tests/fake-sidecar.mjs"
        )
        .into(),
        env: Vec::new(),
        version: "1.2.3".into(),
        dev_bench: false,
        test_providers: false,
        oauth_refresh: true,
        timeouts: Timeouts::default(),
    }
}

/// One request a fake service received.
#[derive(Debug, Clone, Default)]
pub(crate) struct Hit {
    pub path: String,
    pub body: String,
    pub authorization: Option<String>,
}

fn parse(request: &[u8]) -> Option<Hit> {
    let text = String::from_utf8_lossy(request);
    let (head, body) = text.split_once("\r\n\r\n")?;
    let header = |wanted: &str| {
        head.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case(wanted)
                .then(|| value.trim().to_owned())
        })
    };
    let length = header("content-length").and_then(|value| value.parse::<usize>().ok());
    (body.len() >= length.unwrap_or(0)).then(|| Hit {
        path: head.split(' ').nth(1).unwrap_or_default().to_owned(),
        body: body.to_owned(),
        authorization: header("authorization"),
    })
}

/// An HTTP server on 127.0.0.1 that answers every request with JSON. Returns its origin.
pub(crate) async fn fake_service(
    answer: impl Fn(&Hit) -> (u16, Value) + Send + Sync + 'static,
) -> String {
    fake_server("application/json", move |hit| {
        let (status, body) = answer(hit);
        (status, body.to_string())
    })
    .await
}

/// [`fake_service`] with any kind of body.
pub(crate) async fn fake_server(
    content_type: &'static str,
    answer: impl Fn(&Hit) -> (u16, String) + Send + Sync + 'static,
) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut chunk = [0; 1024];
            let hit = loop {
                if let Some(hit) = parse(&request) {
                    break hit;
                }
                match socket.read(&mut chunk).await {
                    Ok(0) | Err(_) => break Hit::default(),
                    Ok(read) => request.extend_from_slice(&chunk[..read]),
                }
            };
            let (status, body) = answer(&hit);
            let response = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: {content_type}\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });
    url
}

/// Answers every token request with a new pair and counts them. `NERVE_TEST_OAUTH_URL`
/// points the `nerve-test-oauth` provider at it.
pub(crate) async fn token_server() -> (String, Arc<AtomicUsize>) {
    let requests = Arc::new(AtomicUsize::new(0));
    let seen = requests.clone();
    let url = fake_service(move |_| {
        let number = seen.fetch_add(1, Ordering::SeqCst) + 1;
        let body = json!({ "access_token": format!("access-{number}"),
            "refresh_token": format!("refresh-{number}"), "expires_in": 3600 });
        (200, body)
    })
    .await;
    (url, requests)
}

/// 1x1 GIF89a.
pub(crate) const TINY_GIF: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff!\xf9\x04\x01\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x01D\0;";

/// An 8-bit RGB PNG; `noisy` makes it incompressible.
pub(crate) fn png(width: u32, height: u32, noisy: bool) -> Vec<u8> {
    let mut state = 12345_u32;
    let image = image::RgbImage::from_fn(width, height, |_, _| {
        image::Rgb(std::array::from_fn(|_| {
            if !noisy {
                return 0x60;
            }
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        }))
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("a png");
    bytes.into_inner()
}

/// Width and height from a PNG header.
pub(crate) fn png_size(data: &[u8]) -> (u32, u32) {
    assert!(data.starts_with(b"\x89PNG"), "not a png");
    let at = |from: usize| u32::from_be_bytes(data[from..from + 4].try_into().expect("size"));
    (at(16), at(20))
}

/// Records effects and client notices in one list, in the order they happen.
#[derive(Default)]
pub(crate) struct Recorder(pub std::sync::Mutex<Vec<String>>);

impl Recorder {
    fn push(&self, entry: String) -> crate::ports::PortFuture<'_, ()> {
        self.0.lock().unwrap().push(entry);
        Box::pin(async {})
    }

    pub(crate) fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

impl crate::effects::AccountEffects for Recorder {
    fn provider_credentials_changed<'a>(&'a self, id: &'a str) -> crate::ports::PortFuture<'a, ()> {
        self.push(format!("provider_credentials_changed {id}"))
    }
    fn provider_signed_in<'a>(&'a self, id: &'a str) -> crate::ports::PortFuture<'a, ()> {
        self.push(format!("provider_signed_in {id}"))
    }
    fn provider_catalog_changed<'a>(&'a self, id: &'a str) -> crate::ports::PortFuture<'a, ()> {
        self.push(format!("provider_catalog_changed {id}"))
    }
    fn account_changed<'a>(&'a self, _: &'a str, id: &'a str) -> crate::ports::PortFuture<'a, ()> {
        self.push(format!("account_changed {id}"))
    }
    fn credential_refreshed<'a>(
        &'a self,
        owner: crate::effects::CredentialOwner<'a>,
    ) -> crate::ports::PortFuture<'a, ()> {
        self.push(format!("credential_refreshed {owner:?}"))
    }
}

impl crate::ports::Notices for Recorder {
    fn publish<'a>(&'a self, kind: &'a str, _: Value) -> crate::ports::PortFuture<'a, ()> {
        self.push(kind.to_owned())
    }
}
