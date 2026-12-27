//! Development slots: `local/slots/N` of this checkout with its own ports, so
//! that development never touches `~/.nerve` or another instance.

use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Inherited values that would point a slot at another instance, or put it in
/// the containment of the daemon that launched us.
const REMOVED: [&str; 7] = [
    "NERVE_ASSETS_DIR",
    "NERVE_CGROUP_ROOT",
    "NERVE_DAEMON_TOKEN",
    "NERVE_GPUI_PERF",
    "NERVE_LINUX_DELEGATED_CGROUP",
    "NERVE_SHUTDOWN_ON_STDIN_CLOSE",
    "NERVE_WEB_DIST",
];

#[derive(Debug, PartialEq)]
pub struct Slot {
    pub number: u16,
    repository: PathBuf,
    pub home: PathBuf,
    pub http: u16,
    pub https: u16,
}

/// Where the slots of a checkout are: `<N>/home` is a Nerve home, and other files of the
/// slot are beside it.
pub fn slots(repository: &Path) -> PathBuf {
    repository.join("local/slots")
}

impl Slot {
    pub fn new(repository: &Path, number: u16) -> Result<Self, String> {
        if !(1..=100).contains(&number) {
            return Err("--slot takes a number from 1 to 100".to_owned());
        }
        let http = 43967 + 2 * (number - 1);
        Ok(Slot {
            number,
            repository: repository.to_owned(),
            home: slots(repository).join(number.to_string()).join("home"),
            http,
            https: http + 1,
        })
    }

    /// Takes `--slot N` out of `args`; slot 1 without it.
    pub fn from_args(repository: &Path, args: &mut Vec<String>) -> Result<Self, String> {
        let mut number = 1;
        if let Some(at) = args.iter().position(|arg| arg == "--slot") {
            number = args
                .get(at + 1)
                .and_then(|value| value.parse().ok())
                .ok_or("--slot takes a number from 1 to 100")?;
            args.drain(at..=at + 1);
        }
        Slot::new(repository, number)
    }

    /// Refuses a folder on the way to the home that is a link or a file, so that nothing is ever
    /// created or written outside this checkout.
    pub fn check_paths(&self) -> Result<(), String> {
        let slots = slots(&self.repository);
        for path in [
            &self.repository.join("local"),
            &slots,
            &slots.join(self.number.to_string()),
            &self.home,
        ] {
            match fs::symlink_metadata(path) {
                Ok(meta) if !meta.is_dir() => {
                    return Err(format!(
                        "{} must be a real directory, not a link or a file",
                        path.display()
                    ));
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("{}: {error}", path.display())),
            }
        }
        Ok(())
    }

    /// The variables of a slot's daemon and client.
    pub fn apply(&self, command: &mut Command) {
        for name in REMOVED {
            command.env_remove(name);
        }
        command
            .env("NERVE_HOME", &self.home)
            .env("NERVE_HOST", "127.0.0.1")
            .env("NERVE_PORT", self.http.to_string())
            .env("NERVE_HTTPS_PORT", self.https.to_string())
            .env("NERVE_ALLOW_REMOTE", "0")
            .env("NERVE_MOBILE_HTTPS", "1")
            .env("NERVE_DESKTOP_DEV_SLOT", self.number.to_string());
        // Extension work on a slot builds against this checkout's SDK.
        if std::env::var_os("NERVE_EXTENSION_SDK_SPEC").is_none() {
            let sdk = self.repository.join("packages/extension-sdk");
            command.env(
                "NERVE_EXTENSION_SDK_SPEC",
                format!("file:{}", sdk.display()),
            );
        }
    }

    /// Whether this slot's daemon already runs. Otherwise the ports have to be
    /// free: another owner is never reused or stopped. A `daemon.json` that
    /// came with a copied home is removed, so that no client follows it.
    pub fn preflight(&self) -> Result<bool, String> {
        self.check_paths()?;
        if self.healthy() {
            return Ok(true);
        }
        for port in [self.http, self.https] {
            assert_free(port)?;
        }
        let record = self.home.join("daemon.json");
        if let Ok(text) = fs::read_to_string(&record) {
            let daemon: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| format!("{}: {e}; inspect it", record.display()))?;
            if daemon["dataDir"]
                .as_str()
                .is_some_and(|dir| Path::new(dir) != self.home)
            {
                fs::remove_file(&record).map_err(|e| format!("{}: {e}", record.display()))?;
            }
        }
        Ok(false)
    }

    /// Whether something on the slot's port accepts this home's token.
    pub fn healthy(&self) -> bool {
        let Ok(token) = fs::read_to_string(self.home.join("secrets/daemon-token")) else {
            return false;
        };
        health(self.http, token.trim()).is_some_and(|answer| {
            answer.starts_with("HTTP/1.1 200") && answer.contains("\"ready\"")
        })
    }
}

fn health(port: u16, token: &str) -> Option<String> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let wait = Duration::from_millis(1500);
    let mut stream = TcpStream::connect_timeout(&address, wait).ok()?;
    stream.set_read_timeout(Some(wait)).ok()?;
    write!(
        stream,
        "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut answer = String::new();
    stream.take(64 * 1024).read_to_string(&mut answer).ok()?;
    Some(answer)
}

fn assert_free(port: u16) -> Result<(), String> {
    let addresses = [
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)),
        SocketAddr::from((Ipv6Addr::UNSPECIFIED, port)),
    ];
    for address in addresses {
        match TcpListener::bind(address) {
            Ok(_) => {}
            // A system without IPv6.
            Err(error)
                if address.is_ipv6()
                    && matches!(
                        error.kind(),
                        std::io::ErrorKind::Unsupported | std::io::ErrorKind::AddrNotAvailable
                    ) => {}
            Err(error) => {
                return Err(format!(
                    "port {port} is not free ({error}); its owner is left alone"
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/slot.rs"]
mod tests;
