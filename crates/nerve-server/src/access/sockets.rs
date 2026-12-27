//! Live WebSockets by principal, so revoking a device or rotating the local
//! token ends its sessions.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio_util::sync::CancellationToken;

use super::gate::Principal;

/// The close code of a revoked credential.
pub const REVOKED_CLOSE_CODE: u16 = 4401;

type Key = Option<String>;

#[derive(Default)]
struct State {
    next: u64,
    by_key: HashMap<Key, HashMap<u64, CancellationToken>>,
}

#[derive(Default, Clone)]
pub struct DeviceSockets {
    state: Arc<Mutex<State>>,
}

/// Held by a socket's task; `revoked` is cancelled when it must close.
pub struct Tracked {
    pub revoked: CancellationToken,
    sockets: DeviceSockets,
    key: Key,
    id: u64,
}

impl Drop for Tracked {
    fn drop(&mut self) {
        let mut state = self.sockets.lock();
        if let Some(set) = state.by_key.get_mut(&self.key) {
            set.remove(&self.id);
            if set.is_empty() {
                state.by_key.remove(&self.key);
            }
        }
    }
}

fn key(principal: &Principal) -> Key {
    principal.device_id().map(str::to_owned)
}

impl DeviceSockets {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn track(&self, principal: &Principal) -> Tracked {
        let revoked = CancellationToken::new();
        let key = key(principal);
        let mut state = self.lock();
        state.next += 1;
        let id = state.next;
        state
            .by_key
            .entry(key.clone())
            .or_default()
            .insert(id, revoked.clone());
        Tracked {
            revoked,
            sockets: self.clone(),
            key,
            id,
        }
    }

    fn close(&self, matching: impl Fn(&Key) -> bool) -> usize {
        let mut closed = 0;
        self.lock().by_key.retain(|key, set| {
            if !matching(key) {
                return true;
            }
            for revoked in set.values() {
                revoked.cancel();
                closed += 1;
            }
            false
        });
        closed
    }

    pub fn close_device(&self, id: &str) -> usize {
        self.close(|key| key.as_deref() == Some(id))
    }

    pub fn close_local(&self) -> usize {
        self.close(Option::is_none)
    }

    /// Everyone but `keep`, the local sockets included.
    pub fn close_all(&self, keep: Option<&str>) -> usize {
        self.close(|key| keep.is_none() || key.as_deref() != keep)
    }
}

#[cfg(test)]
#[path = "tests/sockets.rs"]
mod tests;
