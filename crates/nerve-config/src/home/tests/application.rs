use super::*;
use crate::home::defaults;

fn resolve(env: &[(&str, &str)], argv: &[&str], settings: &Value) -> Result<ResolvedApplication> {
    let env = env
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    let argv: Vec<String> = argv.iter().map(|arg| (*arg).to_owned()).collect();
    resolve_application_configuration(ResolveOptions {
        settings: &schema::decode(settings).unwrap(),
        env: &env,
        argv: &argv,
        data_dir: "/data",
        platform: "linux",
        development: false,
        packaged: None,
        active: None,
        host: HostFacts {
            logical_cpu_count: 8,
            effective_cpu_count: 8,
            total_memory_bytes: 16 * 1024 * 1024 * 1024,
        },
        peers: &|_| Ok(()),
    })
}

#[test]
fn overrides_win_and_block_editing() {
    let resolved = resolve(
        &[("NERVE_PORT", "4000"), ("NERVE_ALLOW_REMOTE", "TRUE")],
        &["--port=5000", "--public-url", "https://a.example:443/path"],
        &defaults::SETTINGS,
    )
    .unwrap();
    assert_eq!(resolved.values.port, 5000);
    assert_eq!(resolved.values.host, "0.0.0.0");
    assert_eq!(resolved.values.public_url, "https://a.example");
    assert_eq!(resolved.values.max_concurrent_model_runs, 10);
    assert_eq!(resolved.values.max_parallel_tools_per_run, 3);
    assert_eq!(resolved.values.max_active_processes, 24);
    let patch = schema::decode(&json!({"network": {"port": 1}})).unwrap();
    let error = assert_application_editable(&resolved.snapshot, &patch, &|_| Ok(())).unwrap_err();
    assert_eq!(
        error.to_string(),
        "This setting is controlled by --port. Unset that override before changing it."
    );
}

#[test]
fn bad_values_fail_loudly() {
    let error = resolve(&[("NERVE_ALLOW_REMOTE", "yes")], &[], &defaults::SETTINGS).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Invalid NERVE_ALLOW_REMOTE=\"yes\". Expected 1, 0, true, or false."
    );
    let error = resolve(&[("NERVE_PORT", "70000")], &[], &defaults::SETTINGS).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Invalid NERVE_PORT=\"70000\". Expected 1-65535."
    );
}
