use super::*;
use crate::access::gate::Via;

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
