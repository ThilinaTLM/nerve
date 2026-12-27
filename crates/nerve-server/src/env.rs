//! What is fixed in the process before the runtime starts: the network
//! variables every child inherits, and the open-file limit.

use std::collections::HashSet;

const PROXY_VARIABLES: [&str; 7] = [
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "npm_config_https_proxy",
    "npm_config_http_proxy",
    "npm_config_proxy",
];
const NO_PROXY_VARIABLES: [&str; 4] = [
    "NO_PROXY",
    "no_proxy",
    "npm_config_noproxy",
    "npm_config_no_proxy",
];
const LOOPBACK: [&str; 3] = ["localhost", "127.0.0.1", "::1"];

/// The variables to set, given how the current ones read.
pub fn network_environment(get: impl Fn(&str) -> Option<String>) -> Vec<(&'static str, String)> {
    let first = |names: &[&str]| {
        names
            .iter()
            .any(|name| get(name).is_some_and(|value| !value.trim().is_empty()))
    };
    let mut set = Vec::new();
    if first(&PROXY_VARIABLES) && !first(&["NODE_USE_ENV_PROXY"]) {
        set.push(("NODE_USE_ENV_PROXY", "1".to_owned()));
    }
    if !first(&["NODE_USE_SYSTEM_CA"]) {
        set.push(("NODE_USE_SYSTEM_CA", "1".to_owned()));
    }

    // The first spelling of an entry wins; loopback is always exempt.
    let values: Vec<String> = NO_PROXY_VARIABLES.iter().filter_map(|n| get(n)).collect();
    let mut seen = HashSet::new();
    let entries: Vec<&str> = values
        .iter()
        .flat_map(|value| value.split(','))
        .chain(LOOPBACK)
        .map(str::trim)
        .filter(|entry| !entry.is_empty() && seen.insert(entry.to_lowercase()))
        .collect();
    let no_proxy = entries.join(",");
    set.push(("NO_PROXY", no_proxy.clone()));
    set.push(("no_proxy", no_proxy));
    set
}

/// Writes [`network_environment`] into the process.
///
/// # Safety
/// No other thread may run: this is the first thing `main` does.
pub unsafe fn prepare_network_environment() {
    for (name, value) in network_environment(|name| std::env::var(name).ok()) {
        // SAFETY: the caller guarantees there is only this thread.
        unsafe { std::env::set_var(name, value) };
    }
}

/// Raises the soft open-file limit to the hard one, as Node does.
pub fn raise_file_limit() {
    #[cfg(unix)]
    // SAFETY: both calls only read or write the struct given to them.
    unsafe {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) == 0 && limit.rlim_cur < limit.rlim_max
        {
            limit.rlim_cur = limit.rlim_max;
            if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) != 0 {
                tracing::warn!("could not raise the open-file limit");
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/env.rs"]
mod tests;
