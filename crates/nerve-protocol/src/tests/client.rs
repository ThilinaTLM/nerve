//! The client state machine: correlation, deadlines and heartbeat.

use std::time::Duration;

use nerve_contracts::{PeerDescriptor, PeerRole, WelcomeData};
use serde_json::{Value, json};
use web_time::Instant;

use super::*;

fn peer(role: PeerRole) -> PeerDescriptor {
    PeerDescriptor {
        role,
        id: None,
        name: None,
        instance_id: None,
    }
}

fn welcome() -> WelcomeData {
    serde_json::from_value(json!({
        "sessionId": "s1",
        "acceptingPeer": { "role": "workbench_server", "id": "srv" },
        "acceptedVersion": 1,
        "capabilities": [],
        "encoding": "json",
        "limits": { "maxMessageBytes": 1000000, "maxBatchEvents": 100, "maxBatchBytes": 1000000 },
        "heartbeat": { "intervalMs": 1000, "timeoutMs": 60000 },
    }))
    .unwrap()
}

fn parsed(frame: &str) -> Value {
    serde_json::from_str(frame).unwrap()
}

fn reply(kind: &str, to: &Value, data: Value) -> String {
    let mut message = message(
        kind,
        &data,
        &peer(PeerRole::WorkbenchServer),
        &peer(PeerRole::Ui),
    );
    message.reply_to = to.as_str().map(str::to_owned);
    frame(&message)
}

#[test]
fn answers_are_matched_to_requests_and_late_ones_expire() {
    let start = Instant::now();
    let (mut session, ready) = ClientSession::<u8>::open(peer(PeerRole::Ui), welcome(), start);
    assert_eq!(parsed(&ready)["data"]["sessionId"], "s1");
    let first = parsed(&session.request("project.list", Value::Null, 1, start));
    assert!(first["data"].get("params").is_none());
    session.request("project.list", json!({}), 2, start);

    let answer = json!({ "ok": true, "method": "project.list", "result": [] });
    let incoming = session.receive(&reply("response", &first["id"], answer), start);
    let Some(Incoming::Response { tag, result }) = incoming else {
        panic!("{incoming:?}");
    };
    assert_eq!((tag, result), (1, Ok(json!([]))));

    let late = session.tick(start + REQUEST_TIMEOUT);
    assert_eq!(late.expired, [2]);
    assert!(!late.lost);
    let beat = late.heartbeat.unwrap();
    assert_eq!(parsed(&beat)["kind"], "heartbeat");
    assert!(session.tick(start + Duration::from_secs(61)).lost);
}

#[test]
fn a_closing_error_ends_the_session() {
    let start = Instant::now();
    let (mut session, _) = ClientSession::<u8>::open(peer(PeerRole::Ui), welcome(), start);
    let request = parsed(&session.request("project.list", json!({}), 7, start));
    let error = json!({
        "code": "INTERNAL_ERROR", "message": "gone", "retryable": false, "close": true,
    });
    let incoming = session.receive(&reply("error", &request["id"], error), start);
    let Some(Incoming::Refused { tag, lost, .. }) = incoming else {
        panic!("{incoming:?}");
    };
    assert_eq!(tag, Some(7));
    assert!(lost.unwrap().ends_with("gone"));
    assert!(session.drain().is_empty());
}
