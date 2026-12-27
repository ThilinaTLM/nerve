//! Provider and runtime failure text → a concise message and a category
//! (`view-models/failure-category.ts`).

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureCategory {
    RateLimit,
    Authentication,
    Connection,
    Provider,
    Harness,
    Unknown,
}

impl FailureCategory {
    /// The category a stored run failure names (`failure.category`).
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "rate_limit" => Self::RateLimit,
            "authentication" => Self::Authentication,
            "connection" => Self::Connection,
            "provider" => Self::Provider,
            "harness" => Self::Harness,
            "unknown" => Self::Unknown,
            _ => return None,
        })
    }

    /// The card's argument text (`CATEGORY_LABELS`).
    pub fn label(self) -> &'static str {
        match self {
            Self::RateLimit => "Rate limit",
            Self::Authentication => "Authentication error",
            Self::Connection => "Connection error",
            Self::Provider => "API error",
            Self::Harness => "Harness error",
            Self::Unknown => "Run error",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NormalizedFailure {
    pub message: String,
    pub category: FailureCategory,
    pub http_status: Option<u16>,
}

/// `needle` with at most one arbitrary character between its two halves
/// (the web's `rate.?limit`). `text` is lowercase.
fn gap(text: &str, head: &str, tail: &str) -> bool {
    text.match_indices(head).any(|(at, _)| {
        let rest = &text[at + head.len()..];
        rest.starts_with(tail)
            || rest
                .chars()
                .next()
                .is_some_and(|c| rest[c.len_utf8()..].starts_with(tail))
    })
}

/// `head`, an optional `middle`, then `tail` (`invalid (?:api )?key`).
fn optional(text: &str, head: &str, middle: &str, tail: &str) -> bool {
    text.contains(&format!("{head}{tail}")) || text.contains(&format!("{head}{middle}{tail}"))
}

fn rate_limit(text: &str) -> bool {
    gap(text, "rate", "limit")
        || [
            "too many requests",
            "usage limit",
            "insufficient_quota",
            "quota exceeded",
            "available balance",
            "out of budget",
        ]
        .iter()
        .any(|p| text.contains(p))
}

fn authentication(text: &str) -> bool {
    ["authentication", "unauthorized", "forbidden"]
        .iter()
        .any(|p| text.contains(p))
        || optional(text, "invalid ", "api ", "key")
        || optional(text, "missing ", "api ", "key")
        || text.contains("auth failed")
}

fn connection(text: &str) -> bool {
    gap(text, "network", "error")
        || gap(text, "connection", "error")
        || gap(text, "connection", "refused")
        || gap(text, "connection", "lost")
        || gap(text, "upstream", "connect")
        || gap(text, "websocket", "closed")
        || gap(text, "websocket", "error")
        || gap(text, "reset before", "headers")
        || [
            "fetch failed",
            "socket hang up",
            "http2 request did not get a response",
            "time out",
            "timed out",
            "timeout",
            "terminated",
            "stream ended",
        ]
        .iter()
        .any(|p| text.contains(p))
}

fn text_field(value: Option<&Value>, key: &str) -> Option<String> {
    let text = value?.get(key)?.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn status_field(value: Option<&Value>) -> Option<u16> {
    let value = value?;
    let n = value.get("status").or_else(|| value.get("statusCode"))?;
    let n = n.as_f64()?;
    (100.0..=599.0).contains(&n).then_some(n.trunc() as u16)
}

struct Structured {
    message: Option<String>,
    kind: Option<String>,
    http_status: Option<u16>,
    parsed: bool,
}

/// A leading three-digit status, then a JSON object with the public message.
fn structured(raw: &str) -> Structured {
    let trimmed = raw.trim_start();
    let digits: String = trimmed.chars().take(3).collect();
    let prefix = digits.len() == 3
        && digits.chars().all(|c| c.is_ascii_digit())
        && trimmed[3..].chars().next().is_none_or(char::is_whitespace);
    let prefixed = prefix.then(|| digits.parse::<u16>().ok()).flatten();
    let json = if prefix {
        trimmed[3..].trim()
    } else {
        raw.trim()
    };
    let none = Structured {
        message: None,
        kind: None,
        http_status: prefixed,
        parsed: false,
    };
    if !json.starts_with('{') {
        return none;
    }
    let Ok(outer) = serde_json::from_str::<Value>(json) else {
        return none;
    };
    if !outer.is_object() {
        return none;
    }
    let inner = outer.get("error").filter(|v| v.is_object());
    let both = |key| text_field(inner, key).or_else(|| text_field(Some(&outer), key));
    Structured {
        message: both("message").or_else(|| both("detail")),
        kind: both("type").or_else(|| both("code")),
        http_status: prefixed
            .or_else(|| status_field(Some(&outer)))
            .or_else(|| status_field(inner)),
        parsed: true,
    }
}

/// Reduces failure text to its public message, with a stable category.
/// `source` is `Some("provider")` or `Some("harness")` when known.
pub fn normalize_run_failure(value: &str, source: Option<&str>) -> NormalizedFailure {
    let raw = value.trim();
    let fallback = if raw.is_empty() { "Run failed." } else { raw };
    let parsed = structured(fallback);
    let message = parsed
        .message
        .clone()
        .unwrap_or_else(|| fallback.to_string());
    let evidence = format!("{} {message}", parsed.kind.as_deref().unwrap_or("")).to_lowercase();
    let status = parsed.http_status;
    let category = if status == Some(429) || rate_limit(&evidence) {
        FailureCategory::RateLimit
    } else if matches!(status, Some(401 | 403)) || authentication(&evidence) {
        FailureCategory::Authentication
    } else if connection(&evidence) {
        FailureCategory::Connection
    } else if source == Some("provider") || parsed.parsed || status.is_some() {
        FailureCategory::Provider
    } else if source == Some("harness") {
        FailureCategory::Harness
    } else {
        FailureCategory::Unknown
    };
    NormalizedFailure {
        message,
        category,
        http_status: status,
    }
}
