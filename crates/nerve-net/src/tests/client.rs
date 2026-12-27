use std::collections::HashMap;

use super::*;

fn settings(env: &[(&str, &str)]) -> NetworkSettings {
    let env: HashMap<String, String> = env
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    NetworkSettings::from_env(|name| env.get(name).cloned())
}

fn proxy(settings: &NetworkSettings, url: &str) -> Option<String> {
    settings
        .proxy_for(&Url::parse(url).expect("url"))
        .map(str::to_string)
}

#[test]
fn only_the_http_proxy_variables_route_traffic() {
    let none = settings(&[("ALL_PROXY", "http://all:1")]);
    assert_eq!(proxy(&none, "https://example.com"), None);
    let npm = settings(&[("npm_config_proxy", "http://npm:1")]);
    assert_eq!(proxy(&npm, "https://example.com"), None);
    let off = settings(&[("HTTPS_PROXY", "http://p:1"), ("NODE_USE_ENV_PROXY", "0")]);
    assert_eq!(proxy(&off, "https://example.com"), None);

    let both = settings(&[
        ("http_proxy", "http://low:1"),
        ("HTTP_PROXY", "http://up:1"),
    ]);
    assert_eq!(
        proxy(&both, "http://example.com").as_deref(),
        Some("http://low:1")
    );
    assert_eq!(
        proxy(&both, "https://example.com").as_deref(),
        Some("http://low:1")
    );
}

#[test]
fn no_proxy_and_loopback_are_excluded() {
    let settings = settings(&[
        ("HTTPS_PROXY", "http://p:1"),
        ("HTTP_PROXY", "http://p:1"),
        ("NO_PROXY", "*.corp.test, .lan,host.test:8443"),
    ]);
    for excluded in [
        "http://localhost:3000",
        "http://127.0.0.1",
        "http://[::1]:5/x",
        "https://a.corp.test",
        "https://corp.test",
        "https://printer.lan",
        "https://host.test:8443",
    ] {
        assert_eq!(proxy(&settings, excluded), None, "{excluded}");
    }
    assert!(proxy(&settings, "https://host.test").is_some());
    assert!(proxy(&settings, "https://notcorp.test").is_some());
}

#[test]
fn builds_with_and_without_system_roots() {
    for value in ["1", "0"] {
        let settings = settings(&[("NODE_USE_SYSTEM_CA", value)]);
        assert!(builder_with(settings).expect("builder").build().is_ok());
    }
    let broken = settings(&[("HTTPS_PROXY", "http://[")]);
    assert!(matches!(builder_with(broken), Err(ClientError::Proxy(_))));
}
