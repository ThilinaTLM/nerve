//! Parity with the TypeScript `web_fetch` (expected values in `tests/golden/web.json`).

use std::path::{MAIN_SEPARATOR, PathBuf};

use nerve_compat::json::canonical_by_locale;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;
use crate::compat_js::CompatBundle;

/// Serves the golden file's routes, and one body over the download limit.
async fn serve(routes: Value) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut chunk = [0; 1024];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let read = stream.read(&mut chunk).await.unwrap_or(0);
                    if read == 0 {
                        return;
                    }
                    request.extend_from_slice(&chunk[..read]);
                }
                let request = String::from_utf8_lossy(&request);
                let target = request.split(' ').nth(1).unwrap_or("/");
                let path = target.split('?').next().unwrap_or("/");
                let (status, headers, body) = match path {
                    "/huge" => (
                        200,
                        "content-type: text/plain\r\n".to_owned(),
                        "x".repeat(MAX_RESPONSE_BYTES + 1),
                    ),
                    path => {
                        let route = &routes[path];
                        let headers = route[1]
                            .as_object()
                            .unwrap()
                            .iter()
                            .map(|(k, v)| format!("{k}: {}\r\n", v.as_str().unwrap()))
                            .collect();
                        (
                            route[0].as_u64().unwrap(),
                            headers,
                            route[2].as_str().unwrap().to_owned(),
                        )
                    }
                };
                let length = if status == 204 {
                    String::new()
                } else {
                    format!("content-length: {}\r\n", body.len())
                };
                let head =
                    format!("HTTP/1.1 {status} X\r\n{headers}{length}connection: close\r\n\r\n");
                let _ = stream.write_all(head.as_bytes()).await;
                if status != 204 {
                    let _ = stream.write_all(body.as_bytes()).await;
                }
            });
        }
    });
    origin
}

fn context(directory: PathBuf) -> WebContext {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    WebContext {
        guard: UrlGuard::default(),
        network: NetworkSettings::default(),
        html: HtmlHost::new(CompatBundle::load(&assets).unwrap()),
        artifact_dir: Some(directory),
        allow_private_network: true,
        cancel: CancellationToken::new(),
    }
}

/// `text` as it stands inside a JSON string.
fn json_text(text: &str) -> String {
    let quoted = Value::from(text).to_string();
    quoted[1..quoted.len() - 1].to_owned()
}

/// Replaces the run's values as the generator does.
fn normalize(value: &Value, origin: &str, directory: &str) -> Value {
    let text = value
        .to_string()
        .replace(origin, "$ORIGIN")
        .replace(&json_text(&format!("{directory}{MAIN_SEPARATOR}")), "$DIR/");
    let mut parts = text.split("$DIR/");
    let mut out = parts.next().unwrap().to_owned();
    for part in parts {
        out.push_str("$DIR/$HASH");
        out.push_str(&part[12..]);
    }
    serde_json::from_str(&out).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn web_fetch_matches_typescript() {
    let golden: Value =
        serde_json::from_str(include_str!("../../../tests/golden/web.json")).unwrap();
    let origin = serve(golden["routes"].clone()).await;
    let directory = std::env::temp_dir().join(format!("nerve-web-test-{}", std::process::id()));
    for case in golden["cases"].as_array().unwrap() {
        let mut context = context(directory.clone());
        context.allow_private_network = case["guarded"] != true;
        let mut args = case["args"].clone();
        let url = args["url"].as_str().unwrap().replace("$ORIGIN", &origin);
        args["url"] = if case["refused"] == true {
            "http://127.0.0.1:1/".into()
        } else {
            url.into()
        };
        let actual = match web_fetch(&context, &args).await {
            Ok(result) => json!({ "result": result }),
            Err(ToolError::Failed {
                code,
                message,
                details,
                ..
            }) => json!({ "error": { "code": code, "message": message, "details": details } }),
            Err(error) => panic!("{error}"),
        };
        let actual = normalize(&actual, &origin, &directory.to_string_lossy());
        let key = if case.get("result").is_some() {
            "result"
        } else {
            "error"
        };
        assert_eq!(
            canonical_by_locale(&actual[key]),
            canonical_by_locale(&case[key]),
            "{}",
            case["args"]
        );
    }
    std::fs::remove_dir_all(&directory).unwrap();
}

/// With a proxy the name is checked here and resolved by the proxy, which may itself be
/// on this machine.
#[tokio::test(flavor = "multi_thread")]
async fn a_guarded_fetch_goes_through_a_proxy_on_this_machine() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy = format!("http://{}", listener.local_addr().unwrap());
    let seen = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = [0; 1024];
        let read = stream.read(&mut request).await.unwrap();
        stream
            .write_all(b"HTTP/1.1 200 X\r\ncontent-type: text/plain\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok")
            .await
            .unwrap();
        String::from_utf8_lossy(&request[..read]).into_owned()
    });
    let directory = std::env::temp_dir().join(format!("nerve-web-proxy-{}", std::process::id()));
    let mut context = context(directory);
    context.allow_private_network = false;
    context.guard = UrlGuard::new(std::sync::Arc::new(|_| {
        Box::pin(async { Ok(vec!["93.184.215.14".to_owned()]) })
    }));
    context.network.http_proxy = Some(proxy);
    let page = download(&context, "http://site.example/a").await.unwrap();
    assert_eq!(page.body, b"ok");
    let request = seen.await.unwrap();
    assert!(
        request.starts_with("GET http://site.example/a "),
        "{request}"
    );
}

/// Where only the proxy reaches the internet, public names do not resolve here.
#[tokio::test(flavor = "multi_thread")]
async fn a_proxy_resolves_what_this_machine_cannot_but_opens_no_private_address() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0; 1024];
            let read = stream.read(&mut request).await.unwrap();
            let request = String::from_utf8_lossy(&request[..read]).into_owned();
            let answer: &[u8] = if request.contains("/redirect") {
                b"HTTP/1.1 302 X\r\nlocation: http://10.0.0.1/\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            } else {
                b"HTTP/1.1 200 X\r\ncontent-type: text/plain\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok"
            };
            stream.write_all(answer).await.unwrap();
        }
    });
    let directory = std::env::temp_dir().join(format!("nerve-web-dns-{}", std::process::id()));
    let mut context = context(directory);
    context.allow_private_network = false;
    context.guard = UrlGuard::new(std::sync::Arc::new(|host| {
        Box::pin(async move {
            match host.as_str() {
                "intranet.example" => Ok(vec!["10.0.0.2".to_owned()]),
                _ => Err(std::io::Error::other("no such host")),
            }
        })
    }));
    let direct = download(&context, "http://site.example/a").await;
    assert!(direct.is_err(), "without a proxy the name has to resolve");
    context.network.http_proxy = Some(proxy);
    let page = download(&context, "http://site.example/a").await.unwrap();
    assert_eq!(page.body, b"ok");
    for refused in [
        "http://10.0.0.1/",
        "http://intranet.example/",
        "http://site.example/redirect",
    ] {
        assert!(download(&context, refused).await.is_err(), "{refused}");
    }
}

#[tokio::test]
async fn a_dropped_connection_is_worded_as_node_does() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let mut answers = ["", "HTTP/1.1 200 OK\r\ncontent-length: 9\r\n\r\nab"].into_iter();
        while let Ok((mut stream, _)) = listener.accept().await {
            let _ = stream.read(&mut [0; 1024]).await;
            let answer = answers.next().unwrap_or_default();
            let _ = stream.write_all(answer.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let context = WebContext {
        guard: UrlGuard::default(),
        network: NetworkSettings::default(),
        html: HtmlHost::new(CompatBundle::load(&assets).unwrap()),
        artifact_dir: None,
        allow_private_network: true,
        cancel: CancellationToken::new(),
    };
    for message in ["fetch failed", "terminated"] {
        let error = download(&context, &origin).await.unwrap_err();
        assert_eq!(error.to_string(), message);
    }
}
