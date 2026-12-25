use super::*;

struct Tunnel;
impl HostSources for Tunnel {
    fn tunnel_host(&self) -> Option<String> {
        Some("box.tail.ts.net".to_owned())
    }
}

fn list(bound: &str, sources: Arc<dyn HostSources>) -> HostAllowlist {
    HostAllowlist::new(bound, "My.Box:80, ", sources).with_addresses(vec!["192.168.1.5".to_owned()])
}

#[test]
fn accepts_loopback_names_configured_hosts_and_the_bound_address() {
    let allow = list("10.0.0.2", Arc::new(NoHostSources));
    for host in [
        "localhost:43967",
        "127.0.0.1",
        "[::1]:80",
        "my.box.",
        "10.0.0.2",
    ] {
        assert!(allow.allows(host, false), "{host}");
    }
    for host in ["", "127.evil.example", "192.168.1.5", "evil.example"] {
        assert!(!allow.allows(host, false), "{host}");
    }
}

#[test]
fn a_wildcard_bind_accepts_the_interface_addresses() {
    let allow = list("::", Arc::new(NoHostSources));
    assert!(allow.allows("192.168.1.5:443", false));
    assert!(!allow.allows("192.168.1.6", false));
}

#[test]
fn the_tunnel_listener_accepts_only_the_tunnel_host() {
    let allow = list("127.0.0.1", Arc::new(Tunnel));
    assert!(allow.allows("box.tail.ts.net", true));
    assert!(!allow.allows("localhost", true));
    assert!(!list("127.0.0.1", Arc::new(NoHostSources)).allows("box.tail.ts.net", true));
}

#[test]
fn rejects_dns_names_that_look_like_loopback_and_takes_any_port() {
    let allow = HostAllowlist::new("127.0.0.1", "", Arc::new(NoHostSources));
    for host in ["localhost", "localhost:3747", "127.0.0.1:1", "[::1]:80"] {
        assert!(allow.allows(host, false), "{host}");
    }
    for host in ["127.0.0.1.evil.example", "0.0.0.0"] {
        assert!(!allow.allows(host, false), "{host}");
    }
}

struct Changing(std::sync::Mutex<Option<String>>);

impl HostSources for Changing {
    fn tunnel_host(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
    fn certificate_hosts(&self) -> Vec<String> {
        vec!["10.0.0.9".to_owned()]
    }
}

#[test]
fn follows_the_tunnel_and_certificate_hosts_as_they_change() {
    let sources = Arc::new(Changing(std::sync::Mutex::new(None)));
    let allow = list("127.0.0.1", sources.clone());
    let host = "pc.tail1234.ts.net";
    assert!(!allow.allows(host, false) && !allow.allows(host, true));
    *sources.0.lock().unwrap() = Some(format!("{host}:8443"));
    assert!(allow.allows(host, false));
    assert!(allow.allows("PC.tail1234.ts.net:443", true));
    assert!(!allow.allows("localhost", true));
    assert!(allow.allows("localhost", false));
    assert!(list("0.0.0.0", sources.clone()).allows("10.0.0.9", false));
}
