use super::*;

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
