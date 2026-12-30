use super::*;
use crate::access::clock;
use crate::access::devices::NewDevice;
use crate::access::gate::Via;
use crate::access::service::{AccessService, RequestMeta};
use crate::http::client::{self, ClientResolution, ConnInfo};
use nerve_contracts::{DeviceKind, DeviceMethod};

fn device(id: &str) -> Principal {
    Principal::Device {
        id: id.to_owned(),
        via: Via::Bearer,
    }
}

#[test]
fn closes_the_sockets_of_one_principal_or_all_but_one() {
    let sockets = DeviceSockets::default();
    let local = sockets.track(&Principal::Local);
    let one = sockets.track(&device("a"));
    let two = sockets.track(&device("b"));
    assert_eq!(sockets.close_device("a"), 1);
    assert!(one.revoked.is_cancelled() && !two.revoked.is_cancelled());
    assert_eq!(sockets.close_all(Some("b")), 1);
    assert!(local.revoked.is_cancelled() && !two.revoked.is_cancelled());
    drop(two);
    assert_eq!(sockets.close_all(None), 0);
}

/// The upgrade tracks through the gate; revoking must reach that socket.
#[tokio::test]
async fn revoking_a_device_or_the_local_token_closes_the_sockets_the_gate_tracked() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("secrets")).unwrap();
    let access = AccessService::open(home.path(), "nt_local".to_owned(), None, clock::system())
        .await
        .unwrap();
    let (created, _) = access
        .devices
        .create(NewDevice {
            name: "Phone",
            kind: DeviceKind::Mobile,
            method: DeviceMethod::Pairing,
            ip: None,
            user_agent: None,
            iroh_key: None,
        })
        .await
        .unwrap();
    let gate = access.gate();
    let theirs = gate.track(&device(&created.id)).unwrap();
    let ours = gate.track(&Principal::Local).unwrap();
    let client = client::resolve(
        &Default::default(),
        ConnInfo::default(),
        &ClientResolution::default(),
    );
    let meta = RequestMeta {
        client: &client,
        user_agent: None,
    };

    access
        .revoke_device(&created.id, "revoked", meta)
        .await
        .unwrap();
    assert!(theirs.revoked.is_cancelled() && !ours.revoked.is_cancelled());
    access.rotate_local_token(meta).await.unwrap();
    assert!(ours.revoked.is_cancelled());
}
