//! What the server adds to the sidecar's inherited environment, as `main.ts` of the
//! reference does for its own process (commit 69effe602, corporate proxy and CA).

const PROXY: [&str; 7] = [
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "npm_config_https_proxy",
    "npm_config_http_proxy",
    "npm_config_proxy",
];
const NO_PROXY: [&str; 4] = [
    "NO_PROXY",
    "no_proxy",
    "npm_config_noproxy",
    "npm_config_no_proxy",
];
const LOOPBACK: [&str; 3] = ["localhost", "127.0.0.1", "::1"];

/// The variables to set, given a way to read the server's environment.
pub fn spawn_environment(read: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    let first = |names: &[&str]| {
        names.iter().any(|name| {
            read(name).is_some_and(|value| !nerve_compat::text::trim(&value).is_empty())
        })
    };
    let mut out = Vec::new();
    if first(&PROXY) && !first(&["NODE_USE_ENV_PROXY"]) {
        out.push(("NODE_USE_ENV_PROXY".to_owned(), "1".to_owned()));
    }
    if !first(&["NODE_USE_SYSTEM_CA"]) {
        out.push(("NODE_USE_SYSTEM_CA".to_owned(), "1".to_owned()));
    }
    let mut entries: Vec<String> = Vec::new();
    let sources = NO_PROXY.iter().filter_map(|name| read(name));
    let all = sources.flat_map(|value| {
        value
            .split(',')
            .map(|entry| nerve_compat::text::trim(entry).to_owned())
            .collect::<Vec<_>>()
    });
    for entry in all.chain(LOOPBACK.iter().map(|entry| (*entry).to_owned())) {
        let lower = nerve_compat::text::to_lower_case(&entry);
        if !entry.is_empty()
            && !entries
                .iter()
                .any(|seen| nerve_compat::text::to_lower_case(seen) == lower)
        {
            entries.push(entry);
        }
    }
    let merged = entries.join(",");
    out.push(("NO_PROXY".to_owned(), merged.clone()));
    out.push(("no_proxy".to_owned(), merged));
    out
}

/// The scripted bench model is a development tool: it needs the opt-in and the slot marker of
/// the dev launcher. Port of `dev-scripted-provider.ts`.
pub fn dev_bench_enabled(read: impl Fn(&str) -> Option<String>) -> bool {
    read("NERVE_DEV_SCRIPTED_PROVIDER").as_deref() == Some("1")
        && read("NERVE_DESKTOP_DEV_SLOT")
            .is_some_and(|slot| !slot.is_empty() && slot.bytes().all(|byte| byte.is_ascii_digit()))
}
