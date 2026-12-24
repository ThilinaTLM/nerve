use super::*;

fn interface(name: &str, address: &str) -> Interface {
    Interface {
        name: name.to_owned(),
        address: address.parse().unwrap(),
    }
}

#[test]
fn offers_certified_networks_best_first_and_skips_bridges() {
    let interfaces = [
        interface("docker0", "172.17.0.1"),
        interface("tailscale0", "100.90.1.2"),
        interface("wlan0", "192.168.1.20"),
        interface("eth0", "192.168.1.21"),
        interface("new0", "10.9.9.9"),
    ];
    let mut certified = certificate_hosts("0.0.0.0", &interfaces[..4]);
    assert_eq!(certified.last().unwrap(), "100.90.1.2");
    certified.push("localhost".into());
    let offered = origins(
        &Listening {
            bound: "0.0.0.0",
            http_port: 3747,
            https_port: 3748,
            certified: &certified,
        },
        &interfaces,
    );
    let labels: Vec<_> = offered.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(
        labels,
        ["Local network (wlan0)", "Local network (eth0)", "Tailscale"]
    );
    assert_eq!(offered[0].origin, "https://192.168.1.20:3748");
    assert_eq!(
        offered[0].setup_origin.as_deref(),
        Some("http://192.168.1.20:3747")
    );
}
