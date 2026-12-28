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

/// Whether the process was started with `signal` ignored, as `nohup` does with SIGHUP.
/// Ask before a handler is installed.
#[cfg(unix)]
pub fn is_ignored(signal: libc::c_int) -> bool {
    // SAFETY: with no new action the call only writes the current one into `action`.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        libc::sigaction(signal, std::ptr::null(), &mut action) == 0
            && action.sa_sigaction == libc::SIG_IGN
    }
}

/// macOS's `OPEN_MAX`. Its hard limit is often "infinity", which `setrlimit` refuses
/// as a soft `RLIMIT_NOFILE`.
#[cfg(unix)]
const MACOS_OPEN_MAX: u64 = 10_240;

/// The soft open-file limit to ask for, if it is above the current one.
#[cfg(unix)]
fn open_file_target(soft: u64, hard: u64, macos: bool) -> Option<u64> {
    let target = if macos {
        hard.min(MACOS_OPEN_MAX)
    } else {
        hard
    };
    (target > soft).then_some(target)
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
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) != 0 {
            return;
        }
        let macos = cfg!(target_os = "macos");
        if let Some(target) = open_file_target(limit.rlim_cur, limit.rlim_max, macos) {
            limit.rlim_cur = target;
            if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) != 0 {
                tracing::warn!("could not raise the open-file limit");
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/env.rs"]
mod tests;
