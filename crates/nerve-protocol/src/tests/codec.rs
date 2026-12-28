use serde_json::{Value, json};

use super::*;

fn frame(change: impl FnOnce(&mut Value)) -> String {
    let mut value = json!({
        "protocol": "nerve",
        "version": 1,
        "id": "msg_1",
        "kind": "ready",
        "ts": "2026-01-01T00:00:00.000Z",
        "source": { "role": "ui" },
        "target": { "role": "workbench_server", "id": "daemon_1" },
        "data": { "sessionId": "ses_1" },
    });
    change(&mut value);
    value.to_string()
}

fn code(frame: &str) -> NerveErrorCode {
    decode(frame, DEFAULT_MAX_MESSAGE_BYTES).unwrap_err().code
}

#[test]
fn reports_each_failure_with_its_code() {
    assert!(decode(&frame(|_| {}), DEFAULT_MAX_MESSAGE_BYTES).is_ok());
    assert_eq!(code("{"), NerveErrorCode::InvalidJson);
    assert_eq!(
        decode(&frame(|_| {}), 10).unwrap_err().code,
        NerveErrorCode::MessageTooLarge
    );
    assert_eq!(
        code(&frame(|v| v["version"] = json!(2))),
        NerveErrorCode::ProtocolVersionUnsupported
    );
    assert_eq!(
        code(&frame(|v| v["extra"] = json!(1))),
        NerveErrorCode::InvalidMessage
    );
    assert_eq!(
        code(&frame(|v| v["kind"] = json!("nope"))),
        NerveErrorCode::UnknownMessageKind
    );
    assert_eq!(
        code(&frame(|v| v["data"]["extra"] = json!(1))),
        NerveErrorCode::InvalidMessage
    );
    assert_eq!(
        code(&frame(|v| v["data"] = json!({}))),
        NerveErrorCode::InvalidMessage
    );
}

#[test]
fn data_a_server_reads_passes_the_whole_schema() {
    let frame = r#"{"protocol":"nerve","version":1,"id":"msg_1","kind":"heartbeat",
        "ts":"2026-01-01T00:00:00.000Z","source":{"role":"ui"},"target":{"role":"workbench_server"},
        "data":{"sessionId":"","sentAt":"now"}}"#;
    let error = decode(frame, DEFAULT_MAX_MESSAGE_BYTES).unwrap_err();
    assert_eq!(error.code, NerveErrorCode::InvalidMessage);
    let issues = &error.details.unwrap()["issues"];
    assert_eq!(issues[0]["path"], "sessionId");
    assert_eq!(issues[1]["path"], "sentAt");
}

#[test]
fn encodes_a_message_like_json_stringify() {
    let mut value: Value = serde_json::from_str(&frame(|_| {})).unwrap();
    value["replyTo"] = json!("msg_0");
    value["data"] = json!({ "b": 1.0, "10": -0.0, "2": [1e21, 0.1, null], "text": "é\u{2028}\n" });
    let message: NerveMessage = serde_json::from_value(value).unwrap();
    assert_eq!(
        encode(&message, usize::MAX).unwrap(),
        nerve_compat::json::stringify(&message).unwrap()
    );
}
