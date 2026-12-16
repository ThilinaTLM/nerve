//! Building and reading Nerve Protocol v1 envelopes.

use nerve_contracts::{NerveMessage, PeerDescriptor, PeerDescriptorRole};
use serde_json::{Map, Value, json};

pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub(crate) fn message_id() -> String {
    crate::create_id("msg")
}

/// Our peer descriptor; stays the same for the whole process.
pub(crate) fn client_peer(client_id: &str, instance_id: &str) -> Value {
    json!({ "role": "ui", "id": client_id, "instanceId": instance_id, "name": "Nerve Native" })
}

pub(crate) fn peer_json(peer: &PeerDescriptor) -> Value {
    let mut map = Map::new();
    let role = match peer.role {
        PeerDescriptorRole::WorkbenchServer => "workbench_server",
        PeerDescriptorRole::Ui => "ui",
        PeerDescriptorRole::DesktopShell => "desktop_shell",
        PeerDescriptorRole::Cli => "cli",
    };
    map.insert("role".into(), role.into());
    if let Some(id) = &peer.id {
        map.insert("id".into(), id.clone().into());
    }
    if let Some(name) = &peer.name {
        map.insert("name".into(), name.clone().into());
    }
    if let Some(instance_id) = &peer.instance_id {
        map.insert("instanceId".into(), instance_id.clone().into());
    }
    Value::Object(map)
}

/// An envelope with no absent optionals serialized (the server's schemas are strict).
pub(crate) fn envelope(
    id: &str,
    kind: &str,
    source: &Value,
    target: &Value,
    data: Value,
) -> String {
    json!({
        "protocol": "nerve",
        "version": 1,
        "id": id,
        "kind": kind,
        "ts": now(),
        "source": source,
        "target": target,
        "data": data,
    })
    .to_string()
}

pub(crate) fn decode(frame: &str) -> Result<NerveMessage, serde_json::Error> {
    serde_json::from_str(frame)
}
