use serde_json::json;

use super::*;

#[test]
fn each_tunnel_state_names_one_action() {
    assert_eq!(describe_tunnel(&json!({ "state": "off" })).summary, "Off");
    assert_eq!(describe_tunnel(&json!(null)).summary, "Off");
    let problem = |problem| describe_tunnel(&json!({ "state": "problem", "problem": problem }));
    assert_eq!(
        problem(json!({ "code": "not_installed" })).link,
        Some(("Download Tailscale", DOWNLOAD_URL.into()))
    );
    assert_eq!(
        problem(json!({ "code": "serve_not_enabled" })).link,
        Some(("Enable Serve", ADMIN_DNS_URL.into()))
    );
    assert_eq!(
        problem(json!({ "code": "permission_denied" })).command,
        Some("sudo tailscale set --operator=$USER".into())
    );
    let in_use = problem(json!({ "code": "port_in_use", "httpsPort": 8443 }));
    assert!(in_use.summary.contains("port 8443") && !in_use.retry);
    assert_eq!(
        problem(json!({ "code": "funnel_enabled", "httpsPort": 443 })).command,
        Some("tailscale funnel --https=443 off".into())
    );
}

#[test]
fn the_pairing_link_prefers_memory_then_the_tunnel() {
    let links = [
        json!({ "kind": "lan", "label": "Local network", "url": "https://10.0.0.2:3748/#pair=A" }),
        json!({ "kind": "tunnel", "label": "Tailscale", "url": "https://a.ts.net/#pair=A" }),
    ];
    assert_eq!(default_link(&links, None, "http://127.0.0.1:1"), 1);
    assert_eq!(
        default_link(&links, Some("Local network"), "http://127.0.0.1:1"),
        0
    );
    let none = pairing_links(&json!({ "code": "AB", "links": [] }), "http://127.0.0.1:1");
    assert_eq!(none[0]["url"], "http://127.0.0.1:1/#pair=AB");
}

#[test]
fn activity_asks_for_one_more_than_it_shows() {
    assert_eq!(activity_limit(10), 11);
    assert_eq!(activity_limit(500), 500);
    assert!(has_more(11, 10) && !has_more(10, 10) && !has_more(500, 500));
}
