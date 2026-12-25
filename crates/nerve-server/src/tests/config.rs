use super::*;

fn run(args: &[&str], env: &[(&str, &str)]) -> Result<Bootstrap, String> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let env = env
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    let settings = serde_json::from_value(defaults::SETTINGS.clone()).unwrap();
    resolve(&args, &env, Path::new("/nerve"), &settings).map_err(|error| error.to_string())
}

#[test]
fn the_command_line_wins_over_the_environment() {
    let config = run(
        &["--port=9", "--host", "::1"],
        &[("NERVE_PORT", "8"), ("NERVE_HOST", "x")],
    )
    .unwrap();
    assert_eq!((config.host.as_str(), config.port), ("::1", 9));
    assert_eq!(run(&[], &[]).unwrap().port, 3747);
}

#[test]
fn a_remote_host_needs_permission_and_bad_values_stop_the_start() {
    assert!(
        run(&["--host", "0.0.0.0"], &[])
            .unwrap_err()
            .starts_with("Refusing to bind")
    );
    assert_eq!(run(&["--allow-remote"], &[]).unwrap().host, "0.0.0.0");
    assert_eq!(
        run(&[], &[("NERVE_ALLOW_REMOTE", "yes")]).unwrap_err(),
        "Invalid NERVE_ALLOW_REMOTE=\"yes\". Expected 1, 0, true, or false."
    );
    assert!(run(&[], &[("NERVE_PORT", "70000")]).is_err());
}

#[test]
fn every_documented_value_switches_the_oauth_refresh_off() {
    let refresh = |value| run(&[], &[("NERVE_OAUTH_REFRESH", value)]).map(|c| c.oauth_refresh);
    for value in ["off", "OFF", "0", "false"] {
        assert_eq!(refresh(value), Ok(false), "{value}");
    }
    assert_eq!(refresh("on"), Ok(true));
    assert_eq!(run(&[], &[]).map(|c| c.oauth_refresh), Ok(true));
    assert!(refresh("no").is_err());
}
