//! The review dialog's texts (the web's `review-format.ts`).

use chrono::{DateTime, Local};
use nerve_client::contracts::{
    ConfigurationReviewDetail as Detail, ConfigurationReviewDetailItemsItem as Item,
    ConfigurationReviewDetailSourcesItem as Source, ConfigurationReviewTargetScope as Scope,
    TrustState,
};

/// Splits text at `backtick` spans into `(text, is_code)`, so the daemon's
/// sentences render with inline code.
pub fn code_spans(text: &str) -> Vec<(&str, bool)> {
    let mut spans = Vec::new();
    let mut plain = 0;
    let mut from = 0;
    while let Some(open) = text[from..].find('`').map(|i| from + i) {
        match text[open + 1..].find('`').map(|i| open + 1 + i) {
            Some(close) if close > open + 1 => {
                if open > plain {
                    spans.push((&text[plain..open], false));
                }
                spans.push((&text[open + 1..close], true));
                plain = close + 1;
                from = plain;
            }
            Some(close) => from = close,
            None => break,
        }
    }
    if plain < text.len() {
        spans.push((&text[plain..], false));
    }
    spans
}

/// "Sub-agent profile · User".
pub fn kind_line(review: &Detail) -> String {
    let scope = match review.target.scope {
        Scope::User => "User",
        Scope::Project => "Project",
    };
    format!("{} · {scope}", review.kind_label)
}

/// Broad items first, then new ones; otherwise the daemon's order.
pub fn ordered_items(items: &[Item]) -> Vec<&Item> {
    let mut ordered: Vec<&Item> = items.iter().collect();
    ordered.sort_by_key(|item| (!item.broad, !item.new));
    ordered
}

/// Scripts first: they are what a decision lets run.
pub fn ordered_sources(sources: &[Source]) -> Vec<&Source> {
    let mut ordered: Vec<&Source> = sources.iter().collect();
    ordered.sort_by_key(|s| s.script != Some(true));
    ordered
}

/// Lists up to this many rows show in full; longer ones collapse to
/// [`SOURCE_PREVIEW`].
pub const SOURCE_COLLAPSE_AFTER: usize = 6;
pub const SOURCE_PREVIEW: usize = 4;

/// "just now", "2 min ago", "3 h ago", "4 d ago", else the date.
pub fn time_ago(iso: &str, now_ms: i64) -> Option<String> {
    let at = DateTime::parse_from_rfc3339(iso).ok()?;
    let seconds = ((now_ms - at.timestamp_millis()) / 1000).max(0);
    Some(match seconds {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86_400 => format!("{} h ago", seconds / 3600),
        86_400..2_592_000 => format!("{} d ago", seconds / 86_400),
        _ => at.with_timezone(&Local).format("%-m/%-d/%Y").to_string(),
    })
}

/// Who changed it, for an item that waits: "Changed outside Nerve's settings
/// · 2 min ago", or "Added …" when it was never decided. Nothing once decided
/// and unchanged.
pub fn change_line(review: &Detail, now_ms: i64) -> Option<String> {
    let pending = review.state == TrustState::NeedsReview;
    if !pending && !review.changed_since_decision {
        return None;
    }
    let verb = if review.changed_since_decision {
        "Changed"
    } else {
        "Added"
    };
    let when = review
        .changed_at
        .as_deref()
        .and_then(|at| time_ago(at, now_ms))
        .map(|when| format!(" · {when}"))
        .unwrap_or_default();
    Some(format!("{verb} outside Nerve's settings{when}"))
}

#[cfg(test)]
#[path = "tests/format.rs"]
mod tests;
