use std::collections::HashMap;

use super::*;

fn prepare(vars: &[(&str, &str)]) -> HashMap<&'static str, String> {
    let vars: HashMap<_, _> = vars.iter().copied().collect();
    network_environment(|name| vars.get(name).map(|v| v.to_string()))
        .into_iter()
        .collect()
}

#[test]
fn merges_no_proxy_and_always_exempts_loopback() {
    let set = prepare(&[
        ("NO_PROXY", " a.example ,LOCALHOST"),
        ("npm_config_noproxy", "A.EXAMPLE,b.example"),
    ]);
    assert_eq!(
        set["NO_PROXY"],
        "a.example,LOCALHOST,b.example,127.0.0.1,::1"
    );
    assert_eq!(set["no_proxy"], set["NO_PROXY"]);
    assert_eq!(set["NODE_USE_SYSTEM_CA"], "1");
    assert!(!set.contains_key("NODE_USE_ENV_PROXY"));
}

#[test]
fn a_proxy_turns_the_node_flag_on_unless_it_is_already_decided() {
    assert_eq!(
        prepare(&[("npm_config_proxy", "http://p")])["NODE_USE_ENV_PROXY"],
        "1"
    );
    let decided = prepare(&[
        ("HTTP_PROXY", "http://p"),
        ("NODE_USE_ENV_PROXY", "0"),
        ("NODE_USE_SYSTEM_CA", "0"),
    ]);
    assert!(!decided.contains_key("NODE_USE_ENV_PROXY"));
    assert!(!decided.contains_key("NODE_USE_SYSTEM_CA"));
}

#[cfg(unix)]
#[test]
fn the_open_file_target_stays_within_what_macos_accepts() {
    assert_eq!(open_file_target(256, u64::MAX, true), Some(MACOS_OPEN_MAX));
    assert_eq!(open_file_target(256, 4096, true), Some(4096));
    assert_eq!(open_file_target(20_000, u64::MAX, true), None);
    assert_eq!(open_file_target(1024, 524_288, false), Some(524_288));
}
