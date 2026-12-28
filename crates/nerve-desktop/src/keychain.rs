//! Device credentials of remote daemons, one per origin, in the OS keychain.
//! Without one the credential is kept for this run only, rather than a bearer
//! secret landing on disk in plain text.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use nerve_client::CredentialStore;

const SERVICE: &str = "Nerve remote daemon";

#[derive(Default)]
pub struct Keychain {
    memory: Mutex<HashMap<String, String>>,
}

impl Keychain {
    fn memory(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.memory.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn entry(origin: &str) -> keyring::Result<keyring::v1::Entry> {
    keyring::v1::Entry::new(SERVICE, origin)
}

impl CredentialStore for Keychain {
    fn load(&self, origin: &str) -> Option<String> {
        if let Some(credential) = self.memory().get(origin) {
            return Some(credential.clone());
        }
        match entry(origin).and_then(|entry| entry.get_password()) {
            Ok(credential) => Some(credential),
            Err(keyring::Error::NoEntry) => None,
            Err(e) => {
                tracing::warn!("Stored remote credential could not be read ({origin}): {e}");
                None
            }
        }
    }

    fn save(&self, origin: &str, credential: &str) {
        self.memory()
            .insert(origin.to_string(), credential.to_string());
        if let Err(e) = entry(origin).and_then(|entry| entry.set_password(credential)) {
            tracing::warn!(
                "OS credential storage is unavailable; the remote device credential is kept for \
                 this session only ({origin}): {e}"
            );
        }
    }

    fn forget(&self, origin: &str) {
        self.memory().remove(origin);
        match entry(origin).and_then(|entry| entry.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => tracing::warn!("could not remove the stored credential ({origin}): {e}"),
        }
    }
}
