use super::*;

fn launch(args: &[&str]) -> DaemonLaunch {
    DaemonLaunch {
        server: "/opt/nerve-server".into(),
        node: "node".into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        env: vec![
            ("NERVE_HOST".into(), "127.0.0.1".into()),
            ("NERVE_ALLOW_REMOTE".into(), "0".into()),
            ("NERVE_ALLOW_UNCONTAINED_PROCESSES".into(), "1".into()),
        ],
        startup_timeout: None,
        login_path: false,
    }
}

fn running(version: &str, host: &str, mobile_https: bool) -> DaemonFile {
    DaemonFile {
        port: 3747,
        data_dir: String::new(),
        version: version.into(),
        host: host.into(),
        mobile_https: mobile_https.then(|| serde_json::json!({})),
    }
}

fn refusal(daemon: DaemonFile, args: &[&str]) -> String {
    check_existing(&daemon, &launch(args))
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default()
}

#[test]
fn a_running_daemon_must_fit_the_launch() {
    let ours = || running(VERSION, "127.0.0.1", false);
    assert_eq!(refusal(ours(), &[]), "");
    assert!(refusal(running("0.0.1", "127.0.0.1", false), &[]).contains("Quit the other Nerve"));
    assert!(refusal(ours(), &["--allow-remote"]).contains("cannot accept LAN clients"));
    assert!(refusal(ours(), &["--host", "0.0.0.0"]).contains("cannot accept LAN clients"));
    assert!(refusal(ours(), &["--mobile-https"]).contains("mobile HTTPS is not enabled"));
    let open = running(VERSION, "0.0.0.0", true);
    assert_eq!(refusal(open, &["--allow-remote", "--mobile-https"]), "");
}

#[test]
fn a_binary_runs_itself_and_a_script_runs_in_node() {
    let mut launch = launch(&["--port", "3800"]);
    let binary = contained_launch(&launch, 1);
    assert_eq!(binary.program, "/opt/nerve-server");
    assert_eq!(binary.args, ["--port", "3800"]);
    launch.server = "/opt/main.js".into();
    let script = contained_launch(&launch, 1);
    assert_eq!(script.program, "node");
    assert_eq!(script.args, ["/opt/main.js", "--port", "3800"]);
}
