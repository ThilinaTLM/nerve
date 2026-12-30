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

#[test]
fn peer_ranges_match_ipv4_ipv6_and_mapped_addresses() {
    let peers = PeerMatcher::new(&["127.0.0.1", "::1", "172.17.0.0/16", "fd00::/8"]).unwrap();
    for address in ["127.0.0.1", "::ffff:127.0.0.1", "172.17.4.9", "fd12::5"] {
        assert!(peers.matches(address), "{address}");
    }
    for address in ["172.18.0.1", "fe80::1"] {
        assert!(!peers.matches(address), "{address}");
    }
}

#[test]
fn forwarded_headers_count_only_from_trusted_peers_with_a_public_url() {
    let pairs = [
        ("x-forwarded-for", "203.0.113.7"),
        ("x-forwarded-proto", "https"),
        ("host", "nerve.example"),
    ];
    let proxy = resolve(&headers(&pairs), from("10.0.0.2"), &proxied());
    assert_eq!(proxy.ip, "203.0.113.7");
    assert!(proxy.secure && proxy.transport_ok && !proxy.local_eligible);
    assert_eq!(proxy.origin, "https://nerve.example");

    let stranger = resolve(&headers(&pairs), from("198.51.100.4"), &proxied());
    assert_eq!(stranger.ip, "198.51.100.4");
    assert!(!stranger.secure && !stranger.transport_ok);

    let no_public_url = ClientResolution {
        public_url: None,
        ..proxied()
    };
    let ignored = resolve(&headers(&pairs), from("10.0.0.2"), &no_public_url);
    assert_eq!(ignored.ip, "10.0.0.2");
    assert!(!ignored.secure);
}

#[test]
fn a_rebound_host_name_is_not_local() {
    let client = resolve(
        &headers(&[("host", "evil.example")]),
        from("127.0.0.1"),
        &ClientResolution::default(),
    );
    assert!(!client.local_eligible);
}

#[test]
fn tunnel_headers_on_the_main_listener_gain_nothing() {
    let client = resolve(
        &headers(&[
            ("host", "pc.tail1234.ts.net:8443"),
            ("x-forwarded-for", "100.64.0.9"),
            ("x-forwarded-proto", "https"),
        ]),
        from("127.0.0.1"),
        &ClientResolution {
            public_url: None,
            trusted_peers: PeerMatcher::new::<&str>(&[]).unwrap(),
            tunnel_origin: Some("https://pc.tail1234.ts.net:8443".parse().unwrap()),
        },
    );
    assert!(!client.secure && !client.transport_ok && !client.local_eligible);
    assert_eq!(client.ip, "127.0.0.1");
}

/// Whatever it claims, an app over iroh is a remote client named by its key.
#[test]
fn an_iroh_app_is_never_local() {
    let mut headers = HeaderMap::new();
    headers.insert("host", "127.0.0.1".parse().unwrap());
    headers.insert("x-forwarded-for", "127.0.0.1".parse().unwrap());
    let conn = ConnInfo {
        iroh_key: Some("0123456789abcdef0123".into()),
        ..ConnInfo::default()
    };
    let client = resolve(&headers, conn, &ClientResolution::default());
    assert!(client.transport_ok && !client.local_eligible && !client.loopback_peer);
    assert_eq!(client.ip, "iroh:0123456789abcdef");
}
