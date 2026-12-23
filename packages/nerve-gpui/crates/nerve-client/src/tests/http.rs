use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use futures::executor::block_on;

use super::*;
use crate::test_support::TestHome;

#[test]
fn multipart_layout() {
    let body = multipart_body(
        "B",
        &[
            Part::text("durationMs", "1500"),
            Part::file("file", "a.wav", "audio/wav", b"RIFF"),
        ],
    );
    let text = String::from_utf8(body).unwrap();
    assert_eq!(
        text,
        "--B\r\nContent-Disposition: form-data; name=\"durationMs\"\r\n\r\n1500\r\n\
             --B\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\n\
             Content-Type: audio/wav\r\n\r\nRIFF\r\n--B--\r\n"
    );
}

#[test]
fn parses_daemon_errors() {
    let e = TranscriptionError::from_response(
        503,
        r#"{"error":{"code":"DICTATION_NOT_READY","message":"Model is loading."}}"#,
    );
    assert_eq!(e.code.as_deref(), Some("DICTATION_NOT_READY"));
    assert_eq!(e.message, "Model is loading.");
    let e = TranscriptionError::from_response(502, "");
    assert_eq!(e.message, "Transcription failed.");
    assert!(
        TranscriptionError::from_response(429, r#"{"error":{"code":"DICTATION_BUSY"}}"#).is_busy()
    );
}

#[test]
fn http_errors_carry_status_and_code() {
    let e = HttpError::from_response(
        409,
        r#"{"error":{"code":"PROJECT_ENTRY_EXISTS","message":"a.txt already exists."}}"#,
        "upload failed",
    );
    assert_eq!(e.status, 409);
    assert_eq!(e.code.as_deref(), Some("PROJECT_ENTRY_EXISTS"));
    assert_eq!(e.to_string(), "a.txt already exists.");
    // Survives anyhow, as the helpers return it.
    let wrapped: anyhow::Error = e.into();
    assert_eq!(wrapped.downcast_ref::<HttpError>().unwrap().status, 409);
    let plain = HttpError::from_response(502, "<html>", "upload failed");
    assert_eq!(plain.code, None);
    assert_eq!(plain.message, "upload failed (502)");
}

#[test]
fn content_range_and_query_encoding() {
    let (range, total) = parse_content_range("bytes 10-19/100").unwrap();
    assert_eq!(
        range,
        ByteRange {
            start: 10,
            end: Some(19)
        }
    );
    assert_eq!(total, Some(100));
    assert_eq!(
        ByteRange {
            start: 5,
            end: None
        }
        .header(),
        "bytes=5-"
    );
    assert_eq!(encode_query("a b/é.rs"), "a%20b/%C3%A9.rs");
}

/// A daemon that answers one request with `reply` and returns what it was sent.
fn serve_once(reply: impl Into<String>) -> (TestHome, JoinHandle<String>) {
    let reply = reply.into();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let home = TestHome::new(listener.local_addr().unwrap().port());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let timeout = Some(Duration::from_secs(5));
        stream.set_read_timeout(timeout).unwrap();
        let (mut request, mut chunk) = (Vec::new(), [0u8; 4096]);
        loop {
            let n = stream.read(&mut chunk).unwrap();
            assert!(n > 0, "the request ended early");
            request.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8(request.clone()).unwrap();
            let Some((head, body)) = text.split_once("\r\n\r\n") else {
                continue;
            };
            let length = head
                .lines()
                .find_map(|l| {
                    l.to_lowercase()
                        .strip_prefix("content-length: ")?
                        .parse()
                        .ok()
                })
                .unwrap_or(0);
            if body.len() >= length {
                stream.write_all(reply.as_bytes()).unwrap();
                return text;
            }
        }
    });
    (home, server)
}

fn reply(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n{headers}\r\n{body}",
        body.len()
    )
}

#[test]
fn a_request_carries_the_token_and_its_json_body() {
    let (home, server) = serve_once(reply("200 OK", "", r#"{"flow":{"id":"f1"}}"#));
    let flow = block_on(start_provider_sign_in(&home.target(), "anthropic")).unwrap();
    assert_eq!(flow["id"], "f1");
    let request = server.join().unwrap();
    assert!(request.starts_with("POST /api/auth/oauth/flows HTTP/1.1\r\n"));
    let head = request.to_lowercase();
    assert!(head.contains("authorization: bearer secret\r\n"));
    assert_eq!(
        head.matches("content-type: application/json\r\n").count(),
        1
    );
    assert!(request.ends_with(r#"{"provider":"anthropic"}"#));
}

#[test]
fn a_refusal_keeps_its_code_and_a_missing_daemon_its_reason() {
    let body = r#"{"error":{"code":"NOT_FOUND","message":"No such provider."}}"#;
    let (home, server) = serve_once(reply("404 Not Found", "", body));
    let error = block_on(delete_provider_credential(&home.target(), "a b")).unwrap_err();
    let http = error.downcast_ref::<HttpError>().unwrap();
    assert_eq!(
        (http.status, http.code.as_deref()),
        (404, Some("NOT_FOUND"))
    );
    let request = server.join().unwrap();
    assert!(request.starts_with("DELETE /api/auth/providers/a%20b HTTP/1.1\r\n"));

    let nowhere = DaemonTarget::new("/nonexistent");
    let error = block_on(get_lifecycle(&nowhere)).unwrap_err();
    assert!(
        error.to_string().contains("no daemon is running"),
        "{error:#}"
    );
}

#[test]
fn media_reports_progress_and_reads_ranges() {
    let body = "x".repeat(200_000);
    let headers = "content-type: application/pdf\r\netag: \"v1\"\r\n";
    let (home, _server) = serve_once(reply("200 OK", headers, &body));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let progress = seen.clone();
    let (target, request) = (home.target(), MediaRequest::default());
    let read = media(&target, "p", "a.pdf", &request, move |done, total| {
        progress.lock().unwrap().push((done, total));
    });
    let read = block_on(read).unwrap();
    assert_eq!(read.bytes.len(), body.len());
    assert_eq!(read.total_size, Some(200_000));
    assert_eq!(read.etag.as_deref(), Some("\"v1\""));
    let seen = seen.lock().unwrap();
    assert!(seen.len() > 1);
    assert_eq!(seen.last(), Some(&(200_000, Some(200_000))));

    let headers = "content-range: bytes 2-4/10\r\n";
    let (home, server) = serve_once(reply("206 Partial Content", headers, "cde"));
    let range = ByteRange {
        start: 2,
        end: Some(4),
    };
    let read = media_range(&home.target(), "p", "a.mp3", range).unwrap();
    assert_eq!(
        (read.bytes.as_slice(), read.total_size),
        (&b"cde"[..], Some(10))
    );
    let request = server.join().unwrap().to_lowercase();
    assert!(request.contains("range: bytes=2-4\r\n"));
}

#[test]
fn a_home_without_a_token_still_tells_why() {
    let lifecycle = r#"{"state":"failed","version":"1.0.0","startedAt":"","message":"m",
        "failure":{"code":"HOME_UNSUPPORTED","message":"too old","retryable":false}}"#;
    let (home, server) = serve_once(reply("200 OK", "", lifecycle));
    let home = home.without_token();
    let read = block_on(get_lifecycle(&home.target())).unwrap();
    assert_eq!(read.failure.unwrap().code, "HOME_UNSUPPORTED");
    let request = server.join().unwrap().to_lowercase();
    assert!(!request.contains("authorization"));
    assert!(block_on(get_upgrade_reports(&home.target())).is_err());
}

#[test]
fn a_retry_names_what_to_set_aside() {
    let lifecycle = r#"{"state":"starting","version":"1.0.0","startedAt":"","message":"m"}"#;
    let (home, server) = serve_once(reply("202 Accepted", "", lifecycle));
    block_on(retry_lifecycle(&home.target(), &["conv_1".into()])).unwrap();
    let request = server.join().unwrap();
    assert!(request.ends_with(r#"{"discardIds":["conv_1"]}"#));
}
