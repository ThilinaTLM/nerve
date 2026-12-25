use serde_json::json;

use super::*;

#[test]
fn only_our_own_serve_entry_is_recognized() {
    let serving = |target: &str, funnel: bool| {
        json!({ "TCP": { "443": { "HTTPS": true } },
            "Web": { "pc.ts.net:443": { "Handlers": { "/": { "Proxy": target } } } },
            "AllowFunnel": { "pc.ts.net:443": funnel } })
    };
    let entry = |status: &Value| {
        serve_entry(
            status,
            "pc.ts.net",
            443,
            "http://127.0.0.1:2",
            Some("http://127.0.0.1:1"),
        )
    };
    assert_eq!(entry(&json!({})), ServeEntry::Absent);
    let ours = serving("http://127.0.0.1:2/", false);
    assert_eq!(entry(&ours), ServeEntry::Ours { funnel: false });
    assert_eq!(
        entry(&serving("http://127.0.0.1:1", false)),
        ServeEntry::Stale
    );
    assert_eq!(
        entry(&serving("http://127.0.0.1:9", false)),
        ServeEntry::Other
    );
    assert!(!funnel_exposes(&ours, "http://127.0.0.1:2"));
    assert!(funnel_exposes(
        &serving("http://127.0.0.1:2", true),
        "http://127.0.0.1:2"
    ));
}

#[test]
fn a_node_must_run_with_a_name_it_has_a_certificate_for() {
    let status = json!({ "BackendState": "Running", "Self": { "DNSName": "PC.ts.net." },
        "CertDomains": ["pc.ts.net"] });
    assert_eq!(
        node_host(&parse_status(&status)),
        Ok("pc.ts.net".to_owned())
    );
    assert_eq!(
        node_host(&parse_status(&json!({}))),
        Err(TunnelProblem::NotRunning)
    );
    let output = "Serve is not enabled.\nhttps://login.tailscale.com/f/serve?node=1\n";
    assert_eq!(
        approval_url(output).as_deref(),
        Some("https://login.tailscale.com/f/serve?node=1")
    );
}

#[cfg(unix)]
#[tokio::test]
async fn an_unapproved_serve_returns_its_link_without_waiting() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let binary = directory.path().join("tailscale");
    let script = "#!/bin/sh\necho https://login.tailscale.com/f/serve?node=1\nexec sleep 30\n";
    std::fs::write(&binary, script).unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(locate(Some(directory.path().into())), Some(binary.clone()));
    let problem = Cli(binary).serve(443, "http://127.0.0.1:1").await;
    assert!(matches!(
        problem,
        Err(TunnelProblem::ServeNotEnabled {
            approval_url: Some(_)
        })
    ));
}
