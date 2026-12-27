//! Where everything lives in a home. The layout is frozen.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// `NERVE_HOME` if it is not blank, else `~/.nerve`. It is not made absolute or canonical.
pub fn resolve_home(nerve_home: Option<OsString>) -> PathBuf {
    match nerve_home {
        Some(home)
            if home
                .to_str()
                .is_none_or(|text| !nerve_compat::text::trim(text).is_empty()) =>
        {
            PathBuf::from(home)
        }
        _ => user_home().join(".nerve"),
    }
}

/// The home directory of the operating system user, not the Nerve home.
pub fn user_home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

/// Removes `.` and `..` and repeated separators without looking at the file system, as
/// Node's `path.join` does.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => out.push(".."),
            },
            other => out.push(other),
        }
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

/// Is `segment` safe as one path segment made from an id?
pub fn is_owner_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

macro_rules! home_paths {
    ($($(#[$doc:meta])* $field:ident = $path:literal,)+) => {
        /// Every known path of one home.
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct HomePaths {
            /// The home as it was given.
            pub home: PathBuf,
            $($(#[$doc])* pub $field: PathBuf,)+
        }

        impl HomePaths {
            pub fn new(home: impl Into<PathBuf>) -> Self {
                let home = home.into();
                HomePaths {
                    $($field: normalize(&home.join($path)),)+
                    home,
                }
            }
        }
    };
}

home_paths! {
    manifest = "manifest.json",
    daemon = "daemon.json",
    config = "config",
    daemon_config = "config/daemon.json",
    ui_config = "config/ui.json",
    permissions_config = "config/permissions.json",
    providers_config = "config/providers.json",
    /// Legacy; read only by released migration steps.
    accounts_config = "config/accounts.json",
    secrets = "secrets",
    master_key = "secrets/master.key",
    credentials = "secrets/credentials.enc",
    local_token = "secrets/daemon-token",
    devices = "secrets/devices.json",
    vapid_keys = "secrets/vapid-keys.json",
    data = "data",
    sqlite = "data/nerve.sqlite",
    conversations = "data/conversations",
    /// Uploaded attachments.
    images = "data/images",
    plans = "data/plans",
    extension_store = "data/extension-store",
    agent = "agent",
    suggestions = "agent/suggestions",
    agent_profiles = "agent/agent-profiles",
    /// The released location; only released migration steps read it.
    legacy_agent_profiles = "data/agent-profiles",
    packs = "packs",
    dictate_clips = "dictate-clips",
    tls = "tls",
    tmp = "tmp",
    cache = "cache",
    query_cache = "cache/query-cache.sqlite",
    logs = "logs",
    access_audit = "logs/access-audit.jsonl",
    crashes = "crashes",
    migrations = "migrations",
    migration_work = "migrations/work",
    migration_failure_report = "migrations/last-failure.json",
    migration_reports = "migrations/reports",
    backups = "backups",
    storage_backups = "backups/storage",
    quarantine_files = "data/quarantine/files",
}

#[cfg(test)]
#[path = "tests/paths.rs"]
mod tests;
