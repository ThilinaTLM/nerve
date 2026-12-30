use serde_json::json;

use super::*;

#[test]
fn a_problem_is_told_in_the_words_of_its_method() {
    assert_eq!(describe(&json!(null)).summary, "Off");
    let status = |method, problem| {
        let status = json!({ "state": "problem", "problem": problem });
        describe(&json!({ "method": method, "status": status }))
    };
    let in_use = json!({ "code": "port_in_use", "httpsPort": 3748 });
    assert!(!status("lan", in_use.clone()).summary.contains("Tailscale"));
    assert!(status("tailscale", in_use).summary.contains("on Tailscale"));
    let failed = json!({ "code": "command_failed", "detail": "No relay answered." });
    assert_eq!(
        status("iroh", failed).detail.as_deref(),
        Some("No relay answered.")
    );
}

#[test]
fn each_tailscale_problem_names_one_action() {
    let problem = |problem| describe_problem(&problem);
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
}

#[test]
fn only_addresses_another_device_can_pair_at_are_offered() {
    let code = json!({ "code": "AB", "links": [] });
    let links = pairing_links(&code, "https://nerve.example.com");
    assert_eq!(links[0]["url"], "https://nerve.example.com/#pair=AB");
    assert_eq!(link_address(&links[0]), "https://nerve.example.com");
    for origin in [
        "http://127.0.0.1:1",
        "https://localhost:1",
        "http://10.0.0.2:1",
        "",
    ] {
        assert!(pairing_links(&code, origin).is_empty(), "{origin}");
    }
}

#[test]
fn activity_asks_for_one_more_than_it_shows() {
    assert_eq!(activity_limit(10), 11);
    assert_eq!(activity_limit(500), 500);
    assert!(has_more(11, 10) && !has_more(10, 10) && !has_more(500, 500));
}
