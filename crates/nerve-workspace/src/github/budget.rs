//! The GitHub request budget of one host, shared by every repository.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use reqwest::header::HeaderMap;

/// Minimum spacing between the starts of two probe cycles.
const MIN_SPACING_MS: i64 = 250;
/// Below this share of the limit, polling is stretched.
const LOW_RATIO: f64 = 0.2;

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

fn number(headers: &HeaderMap, name: &str) -> Option<i64> {
    header(headers, name)?.trim().parse().ok()
}

/// `Sun, 06 Nov 1994 08:49:37 GMT`, the form HTTP dates take.
fn http_date(text: &str) -> Option<i64> {
    let mut parts = text.split_whitespace().skip(1);
    let day: u32 = parts.next()?.parse().ok()?;
    let month = parts.next()?;
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = months.iter().position(|name| *name == month)? as i64 + 1;
    let year: i64 = parts.next()?.parse().ok()?;
    let mut time = parts
        .next()?
        .split(':')
        .map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (time.next()??, time.next()??, time.next()??);
    // Days since 1970-01-01 of a proleptic Gregorian date.
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let of_era = shifted - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + i64::from(day) - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    Some((days * 86_400 + hour * 3600 + minute * 60 + second) * 1000)
}

/// Until when to wait after a rate limit, the `failures`-th in a row from zero.
pub fn rate_limit_backoff(now: i64, failures: u32, headers: &HeaderMap) -> i64 {
    let exponential = now + 60_000 * (1 << failures.min(6));
    let retry = match header(headers, "retry-after") {
        // A missing header counts as zero seconds.
        None => now,
        Some(text) => match text.trim().parse::<i64>() {
            Ok(seconds) => now.saturating_add(seconds.saturating_mul(1000)),
            Err(_) => http_date(text).unwrap_or(0),
        },
    };
    let reset = match number(headers, "x-ratelimit-reset") {
        Some(reset) if header(headers, "x-ratelimit-remaining") == Some("0") => {
            reset.saturating_mul(1000)
        }
        _ => 0,
    };
    exponential.max(retry).max(reset)
}

/// Tracks the last rate limit headers, one shared backoff for primary and
/// secondary limits, and spaces out the starts of probe cycles.
#[derive(Clone, Debug, Default)]
pub struct RateBudget {
    pub remaining: Option<u64>,
    pub limit: Option<u64>,
    reset_at: Option<i64>,
    blocked_until: i64,
    failures: u32,
    next_slot: i64,
}

impl RateBudget {
    pub fn observe(&mut self, headers: &HeaderMap) {
        if let Some(remaining) = number(headers, "x-ratelimit-remaining") {
            self.remaining = Some(remaining.max(0) as u64);
        }
        if let Some(limit) = number(headers, "x-ratelimit-limit") {
            self.limit = Some(limit.max(0) as u64);
        }
        if let Some(reset) = number(headers, "x-ratelimit-reset") {
            self.reset_at = Some(reset.saturating_mul(1000));
        }
    }

    /// Until when requests must not start; zero when free.
    pub fn blocked_until(&self, now: i64) -> i64 {
        if self.blocked_until > now {
            self.blocked_until
        } else {
            0
        }
    }

    /// A limit was hit; every repository waits. Returns the end of the block.
    pub fn limited(&mut self, now: i64, headers: &HeaderMap) -> i64 {
        self.observe(headers);
        let until = rate_limit_backoff(now, self.failures, headers);
        self.failures = self.failures.saturating_add(1);
        self.blocked_until = self.blocked_until.max(until);
        self.blocked_until
    }

    pub fn succeeded(&mut self) {
        self.failures = 0;
    }

    /// The budget is nearly spent and not yet reset.
    pub fn low(&self, now: i64) -> bool {
        match (self.limit, self.remaining) {
            (Some(limit), Some(remaining)) if limit > 0 => {
                (remaining as f64 / limit as f64) < LOW_RATIO
                    && self.reset_at.is_none_or(|reset| reset > now)
            }
            _ => false,
        }
    }

    /// Claims the start of the next probe cycle: not before a block ends and
    /// spaced after the previous claim.
    pub fn reserve(&mut self, now: i64) -> i64 {
        let at = now.max(self.blocked_until).max(self.next_slot);
        self.next_slot = at + MIN_SPACING_MS;
        at
    }
}

/// The budgets of every host, shared by pull request and issue sync.
#[derive(Clone, Default)]
pub struct Budgets(Arc<Mutex<HashMap<String, RateBudget>>>);

impl Budgets {
    /// `None` without a host.
    pub fn with<T>(&self, host: &str, act: impl FnOnce(&mut RateBudget) -> T) -> Option<T> {
        if host.is_empty() {
            return None;
        }
        let mut hosts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Some(act(hosts.entry(host.to_string()).or_default()))
    }
}
