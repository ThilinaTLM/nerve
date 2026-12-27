//! Timestamps as JavaScript writes and reads them.

use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now_ms() -> i64 {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    since_epoch.as_millis() as i64
}

/// `new Date().toISOString()`.
pub(crate) fn now_iso() -> String {
    nerve_compat::date::to_iso_string(now_ms()).unwrap_or_default()
}

/// Zod's `datetime()`: a date and time in UTC, written with `Z`.
pub(crate) fn is_utc_datetime(text: &str) -> bool {
    text.len() > 11
        && text.as_bytes()[10] == b'T'
        && text.ends_with('Z')
        && nerve_compat::date::parse(text).is_some()
}

/// `Date.parse` of a UTC timestamp.
pub(crate) fn epoch_ms(text: &str) -> Option<i64> {
    nerve_compat::date::parse(text).map(|parsed| parsed.epoch_ms(0))
}
