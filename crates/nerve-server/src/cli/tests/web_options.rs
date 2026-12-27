use super::*;

fn options(args: &[&str]) -> anyhow::Result<WebOptions> {
    parse(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
}

#[test]
fn the_command_line_is_strict() {
    let parsed = options(&["--", "pair", "--ttl=60", "--port", "4000"]).unwrap();
    assert_eq!(
        (parsed.command, parsed.ttl_seconds, parsed.port),
        (Command::Pair, 60, 4000)
    );
    assert_eq!(
        options(&["serve"]).unwrap_err().to_string(),
        "Unknown command: serve"
    );
    assert_eq!(
        options(&["--ttl", "10"]).unwrap_err().to_string(),
        "--ttl needs a number from 30 to 300."
    );
}

#[test]
fn runs_both_parts_unless_told_otherwise() {
    let plain = options(&[]).unwrap();
    assert_eq!(plain.command, Command::Serve);
    assert_eq!(
        (plain.daemon, plain.tailscale, plain.port),
        (true, false, 3750)
    );
    let page = options(&["--", "--no-daemon", "--port", "4000"]).unwrap();
    assert_eq!((page.daemon, page.port), (false, 4000));
    assert_eq!(options(&["pair", "--ttl", "300"]).unwrap().ttl_seconds, 300);
}

#[test]
fn refuses_mistakes_instead_of_ignoring_them() {
    for args in [
        &["par"][..],
        &["pair", "now"],
        &["--no-deamon"],
        &["--port", "x"],
        &["pair", "--ttl", "301"],
    ] {
        assert!(options(args).is_err(), "{args:?}");
    }
}

#[test]
fn the_page_and_the_server_never_share_a_tailscale_port() {
    let port = |server| page_tailscale_port(server);
    assert_eq!(port(Some("https://pc.tail1.ts.net")), 8443);
    assert_eq!(port(Some("https://pc.tail1.ts.net:8443")), 10_000);
    assert_eq!(port(None), 8443);
}

#[test]
fn the_page_opens_only_for_a_failure_it_can_resolve() {
    let failure = serde_json::json!({ "code": "MIGRATION_FAILED", "retryable": false });
    assert!(!recoverable_in_browser(&serde_json::Value::Null));
    assert!(!recoverable_in_browser(&failure));
    for field in ["retryable", "rollbackAvailable"] {
        let mut resolvable = failure.clone();
        resolvable[field] = true.into();
        assert!(recoverable_in_browser(&resolvable), "{field}");
    }
}
