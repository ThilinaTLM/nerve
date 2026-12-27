//! The age of a timestamp in its largest whole unit, as the web's
//! `relativeTimeLabel` (`ui-kit/display/time.ts`): "now", "5m", "3h", "2d",
//! "4w", "6mo", "1y"; the long style reads "just now", "5m ago", …. Every
//! unit rounds down, so "1h" means at least an hour has passed.

use chrono::DateTime;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RelativeStyle {
    /// "now", "5m": dense rows.
    #[default]
    Compact,
    /// "just now", "5m ago": prose and popover rows.
    Long,
}

/// The age of `timestamp` (RFC 3339) at `now_ms` (milliseconds since the
/// epoch). Empty for a missing or unparsable timestamp; a future one reads
/// as now.
pub fn relative_time_label(timestamp: Option<&str>, style: RelativeStyle, now_ms: i64) -> String {
    let Some(then) = timestamp.and_then(|ts| DateTime::parse_from_rfc3339(ts).ok()) else {
        return String::new();
    };
    let age = compact_age((now_ms - then.timestamp_millis()).max(0));
    match style {
        RelativeStyle::Compact => age,
        RelativeStyle::Long if age == "now" => "just now".to_string(),
        RelativeStyle::Long => format!("{age} ago"),
    }
}

/// The current time in milliseconds since the epoch.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn compact_age(ms: i64) -> String {
    let sec = ms / 1000;
    if sec < 60 {
        return "now".to_string();
    }
    let min = sec / 60;
    if min < 60 {
        return format!("{min}m");
    }
    let hr = min / 60;
    if hr < 24 {
        return format!("{hr}h");
    }
    let day = hr / 24;
    if day < 7 {
        return format!("{day}d");
    }
    let wk = day / 7;
    if wk < 5 {
        return format!("{wk}w");
    }
    let mo = day / 30;
    if mo < 12 {
        return format!("{mo}mo");
    }
    format!("{}y", mo / 12)
}

#[cfg(test)]
#[path = "tests/relative_time.rs"]
mod tests;
