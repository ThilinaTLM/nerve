use super::*;

fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
    pairs
        .iter()
        .map(|(name, value)| {
            (
                header::HeaderName::from_static(name),
                value.parse().unwrap(),
            )
        })
        .collect()
}

fn from(peer: &str) -> ConnInfo {
    ConnInfo {
        peer: Some(peer.parse().unwrap()),
        ..ConnInfo::default()
    }
}

fn proxied() -> ClientResolution {
    ClientResolution {
        public_url: Some("https://nerve.example/".parse().unwrap()),
        trusted_peers: PeerMatcher::new(&["10.0.0.0/8"]).unwrap(),
        tunnel_origin: None,
    }
}

#[test]
fn a_plain_loopback_request_is_local() {
    let client = resolve(
        &headers(&[("host", "localhost:1")]),
        from("::ffff:127.0.0.1"),
        &ClientResolution::default(),
    );
    assert!(client.local_eligible && client.transport_ok && !client.secure);
    assert_eq!(client.origin, "http://localhost:1");
}

#[test]
fn a_forwarding_header_removes_local_trust_even_from_an_untrusted_peer() {
    let client = resolve(
        &headers(&[("host", "localhost"), ("x-forwarded-proto", "https")]),
        from("127.0.0.1"),
        &ClientResolution::default(),
    );
    assert!(!client.local_eligible && !client.transport_ok && !client.secure);
}

#[test]
fn a_trusted_proxy_supplies_address_host_and_scheme() {
    let client = resolve(
        &headers(&[
            ("host", "internal"),
            ("x-forwarded-for", "1.1.1.1, 2.2.2.2, 10.0.0.9"),
            ("x-forwarded-host", "nerve.example"),
            ("x-forwarded-proto", "https"),
        ]),
        from("10.1.2.3"),
        &proxied(),
    );
    assert_eq!(client.ip, "2.2.2.2");
    assert_eq!(client.host, "nerve.example");
    assert_eq!(client.origin, "https://nerve.example");
    assert!(client.secure && client.transport_ok && !client.local_eligible);
}

#[test]
fn a_tunnel_request_is_remote_and_secure() {
    let conn = ConnInfo {
        via_tunnel: true,
        ..from("127.0.0.1")
    };
    let client = resolve(
        &headers(&[
            ("host", "localhost"),
            ("x-forwarded-for", "9.9.9.9, 100.64.0.1"),
        ]),
        conn,
        &ClientResolution::default(),
    );
    assert_eq!(client.ip, "100.64.0.1");
    assert!(client.secure && !client.local_eligible);
}

#[test]
fn refuses_a_malformed_peer_range() {
    for spec in ["10.0.0.0/33", "example.com", "10.0.0.0/8/1", "10.0.0.0/+8"] {
        assert!(PeerMatcher::new(&[spec]).is_err(), "{spec}");
    }
}
