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
