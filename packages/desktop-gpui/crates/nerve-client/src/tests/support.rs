//! A Nerve home for tests that talk to a fake daemon on a local port.

use std::path::PathBuf;

use crate::DaemonTarget;

pub(crate) struct TestHome(PathBuf);

impl TestHome {
    /// The home of a daemon on `port` whose token is `secret`.
    pub(crate) fn new(port: u16) -> Self {
        let home = std::env::temp_dir().join(crate::create_id("nerve-client-test"));
        std::fs::create_dir_all(home.join("secrets")).unwrap();
        std::fs::write(home.join("secrets/daemon-token"), "secret\n").unwrap();
        let daemon = serde_json::json!({ "port": port, "dataDir": home });
        std::fs::write(home.join("daemon.json"), daemon.to_string()).unwrap();
        Self(home)
    }

    pub(crate) fn target(&self) -> DaemonTarget {
        DaemonTarget::new(&self.0)
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
