//! Time and ids, replaceable so that a test seed decides a whole run.

use std::time::{SystemTime, UNIX_EPOCH};

pub trait Clock: Send + Sync {
    /// Milliseconds since the Unix epoch.
    fn now_ms(&self) -> i64;

    /// `new Date().toISOString()`.
    fn now(&self) -> String {
        nerve_compat::date::to_iso_string(self.now_ms()).unwrap_or_default()
    }
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as i64)
            .unwrap_or_default()
    }
}

pub trait IdSource: Send + Sync {
    /// A new `{prefix}_{ulid}`.
    fn create(&self, prefix: &str) -> String;
}

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

pub struct RandomIds;

impl IdSource for RandomIds {
    fn create(&self, prefix: &str) -> String {
        let mut random = [0u8; 16];
        // Without randomness ids could repeat; no server can run on such a system.
        getrandom::fill(&mut random).expect("the system has no randomness source");
        let mut time = SystemClock.now_ms() as u64;
        let mut encoded = [0u8; 26];
        for slot in encoded[..10].iter_mut().rev() {
            *slot = ALPHABET[(time % 32) as usize];
            time /= 32;
        }
        for (slot, byte) in encoded[10..].iter_mut().zip(random) {
            *slot = ALPHABET[(byte % 32) as usize];
        }
        format!("{prefix}_{}", String::from_utf8_lossy(&encoded))
    }
}
