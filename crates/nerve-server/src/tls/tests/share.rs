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

const REFERENCE: [(&str, &str); 6] = [
    ("tailscale0", "100.101.2.3"),
    ("docker0", "172.17.0.1"),
    ("wlan0", "192.168.1.20"),
    ("eth0", "10.0.0.5"),
    ("wg0", "10.8.0.2"),
    ("lo0", "127.0.0.1"),
];

fn offered(bound: &str, certified: &[&str]) -> Vec<ShareOrigin> {
    let interfaces: Vec<_> = REFERENCE[..5]
        .iter()
        .map(|(name, address)| interface(name, address))
        .collect();
    let certified: Vec<String> = certified.iter().map(|host| (*host).to_owned()).collect();
    let listening = Listening {
        bound,
        http_port: 3747,
        https_port: 3748,
        certified: &certified,
    };
    origins(&listening, &interfaces)
}

fn all() -> Vec<&'static str> {
    let mut hosts: Vec<_> = REFERENCE.iter().map(|(_, address)| *address).collect();
    hosts.push("localhost");
    hosts
}

#[test]
fn lists_one_origin_per_reachable_network_local_first() {
    let listed: Vec<_> = offered("0.0.0.0", &all())
        .into_iter()
        .map(|o| (o.label, o.origin, o.setup_origin.unwrap()))
        .collect();
    let expected = [
        ("Local network (wlan0)", "192.168.1.20"),
        ("Local network (eth0)", "10.0.0.5"),
        ("Tailscale", "100.101.2.3"),
        ("VPN", "10.8.0.2"),
    ]
    .map(|(label, address)| {
        (
            label.to_owned(),
            format!("https://{address}:3748"),
            format!("http://{address}:3747"),
        )
    });
    assert_eq!(listed, expected);
}

#[test]
fn omits_addresses_the_certificate_does_not_cover() {
    let listed = offered("0.0.0.0", &["192.168.1.20", "localhost", "127.0.0.1"]);
    let labels: Vec<_> = listed.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(labels, ["Local network"]);
}

#[test]
fn a_specific_bind_offers_only_that_address_and_loopback_none() {
    let listed = offered("100.101.2.3", &all());
    let origins: Vec<_> = listed.iter().map(|o| o.origin.as_str()).collect();
    assert_eq!(origins, ["https://100.101.2.3:3748"]);
    assert!(offered("127.0.0.1", &all()).is_empty());
}
