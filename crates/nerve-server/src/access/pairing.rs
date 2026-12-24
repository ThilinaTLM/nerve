//! One-time pairing codes. Memory only: a restart invalidates them. A code is
//! single use, short lived and dies after five failed redeems anywhere.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use nerve_contracts::PairingPurpose;

use super::limiter::FailureLimiter;
use super::random::{self, RandomError};

/// Crockford base32.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_LENGTH: usize = 8;
const GUESSES_PER_CODE: u32 = 5;

struct Pending {
    purpose: PairingPurpose,
    expires_at: i64,
    guesses: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IssuedCode {
    /// `XXXX-XXXX`.
    pub code: String,
    /// Unix milliseconds.
    pub expires_at: i64,
    pub purpose: PairingPurpose,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Redeem {
    Ok(PairingPurpose),
    Invalid,
    RateLimited { retry_after: u64 },
}

pub struct PairingCodes {
    codes: Mutex<HashMap<String, Pending>>,
    limiter: FailureLimiter,
}

/// Upper case without separators, with the letters people mistype folded.
fn normalize(input: &str) -> String {
    input
        .to_uppercase()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| match c {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect()
}

impl Default for PairingCodes {
    fn default() -> Self {
        PairingCodes {
            codes: Mutex::default(),
            limiter: FailureLimiter::new(10, 30, Duration::from_secs(600)),
        }
    }
}

impl PairingCodes {
    fn codes(&self, now: i64) -> std::sync::MutexGuard<'_, HashMap<String, Pending>> {
        let mut codes = self.codes.lock().unwrap_or_else(|e| e.into_inner());
        codes.retain(|_, pending| pending.expires_at > now);
        codes
    }

    pub fn create(
        &self,
        purpose: PairingPurpose,
        ttl_seconds: u64,
        now: i64,
    ) -> Result<IssuedCode, RandomError> {
        let mut codes = self.codes(now);
        let code = loop {
            // 32 divides 256, so every letter is equally likely.
            let code: String = random::bytes::<CODE_LENGTH>()?
                .iter()
                .map(|byte| char::from(ALPHABET[usize::from(byte % 32)]))
                .collect();
            if !codes.contains_key(&code) {
                break code;
            }
        };
        let expires_at = now + i64::try_from(ttl_seconds).unwrap_or(0) * 1000;
        let formatted = format!("{}-{}", &code[..4], &code[4..]);
        codes.insert(
            code,
            Pending {
                purpose,
                expires_at,
                guesses: 0,
            },
        );
        Ok(IssuedCode {
            code: formatted,
            expires_at,
            purpose,
        })
    }

    /// Checks and consumes a code.
    pub fn redeem(&self, code: &str, ip: &str, now: i64) -> Redeem {
        let at = Instant::now();
        if let Some(retry_after) = self.limiter.check(ip, at) {
            return Redeem::RateLimited { retry_after };
        }
        let mut codes = self.codes(now);
        match codes.remove(&normalize(code)) {
            Some(pending) => {
                self.limiter.record_success(ip);
                Redeem::Ok(pending.purpose)
            }
            None => {
                self.limiter.record_failure(ip, at);
                codes.retain(|_, pending| {
                    pending.guesses += 1;
                    pending.guesses < GUESSES_PER_CODE
                });
                Redeem::Invalid
            }
        }
    }

    /// The seconds `ip` has to wait before it may redeem.
    pub fn blocked(&self, ip: &str) -> Option<u64> {
        self.limiter.check(ip, Instant::now())
    }

    pub fn pending(&self, now: i64) -> usize {
        self.codes(now).len()
    }
}

#[cfg(test)]
#[path = "tests/pairing.rs"]
mod tests;
