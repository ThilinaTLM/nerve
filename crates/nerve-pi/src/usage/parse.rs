//! The payloads of the three usage endpoints, normalized to the contract's
//! `SubscriptionUsage`.

use crate::ids::now_ms;
use nerve_compat::{base64, date, text};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UsageProvider {
    Anthropic,
    OpenaiCodex,
    GithubCopilot,
}

impl UsageProvider {
    pub const ALL: [UsageProvider; 3] = [Self::Anthropic, Self::OpenaiCodex, Self::GithubCopilot];

    pub fn id(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenaiCodex => "openai-codex",
            Self::GithubCopilot => "github-copilot",
        }
    }

    /// Names the files of the cache directory.
    pub(super) fn cache_name(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenaiCodex => "codex",
            Self::GithubCopilot => "copilot",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Overage {
    pub permitted: bool,
    pub used: f64,
}

/// A member that may be absent, or present and `null`.
fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Option<f64>>, D::Error> {
    Option::<f64>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quota {
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub unit: Option<String>,
    pub used_percent: Option<f64>,
    pub resets_at: Option<String>,
    pub reset_after_seconds: Option<f64>,
    pub window_minutes: Option<f64>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        default,
        deserialize_with = "present"
    )]
    pub used: Option<Option<f64>>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        default,
        deserialize_with = "present"
    )]
    pub limit: Option<Option<f64>>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub unlimited: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub exhausted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub overage: Option<Overage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub provider: UsageProvider,
    pub quotas: Vec<Quota>,
    #[serde(default)]
    pub plan_type: Option<String>,
    pub updated_at: String,
}

fn usage(provider: UsageProvider, quotas: Vec<Quota>, plan_type: Option<String>) -> Usage {
    Usage {
        provider,
        quotas,
        plan_type,
        updated_at: iso(now_ms() as f64).unwrap_or_default(),
    }
}

fn iso(ms: f64) -> Option<String> {
    date::to_iso_string(ms as i64)
}

/// A finite number, or a string holding one.
fn number(value: &Value) -> Option<f64> {
    let number = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(number) => text::trim(number).parse().ok(),
        _ => None,
    };
    number.filter(|number| number.is_finite())
}

/// `??`: the first of the two members that is not null.
fn either<'a>(value: &'a Value, first: &str, second: &str) -> &'a Value {
    if value[first].is_null() {
        &value[second]
    } else {
        &value[first]
    }
}

fn iso_date(value: &Value) -> Option<String> {
    let value = text::trim(value.as_str()?);
    if value.is_empty() {
        return None;
    }
    iso(date::parse(value)?.epoch_ms(0) as f64)
}

fn window_quota(
    id: &str,
    label: &str,
    used_percent: Option<f64>,
    resets_at: Option<String>,
    reset_after_seconds: Option<f64>,
    window_minutes: Option<f64>,
) -> Quota {
    Quota {
        id: id.to_owned(),
        label: label.to_owned(),
        used_percent,
        resets_at,
        reset_after_seconds,
        window_minutes,
        ..Quota::default()
    }
}

/// `five_hour` and `seven_day`.
pub fn parse_anthropic(body: &str) -> Option<Usage> {
    let parsed: Value = serde_json::from_str(body).ok()?;
    let windows = [
        ("five_hour", "session", "Session", 5.0 * 60.0),
        ("seven_day", "weekly", "Weekly", 7.0 * 24.0 * 60.0),
    ];
    let quotas: Vec<Quota> = windows
        .into_iter()
        .filter_map(|(member, id, label, minutes)| {
            let raw = &parsed[member];
            let used = number(&raw["utilization"]);
            let resets_at = iso_date(&raw["resets_at"]);
            (used.is_some() || resets_at.is_some())
                .then(|| window_quota(id, label, used, resets_at, None, Some(minutes)))
        })
        .collect();
    (!quotas.is_empty()).then(|| usage(UsageProvider::Anthropic, quotas, None))
}

struct Window {
    used_percent: Option<f64>,
    reset_after: Option<f64>,
    minutes: Option<f64>,
}

fn window(raw: &Value, now: f64) -> Option<Window> {
    let used_percent = number(either(raw, "used_percent", "usedPercent"));
    let reset_after =
        number(either(raw, "reset_after_seconds", "resetAfterSeconds")).or_else(|| {
            let at = number(either(raw, "reset_at", "resetAt"))?;
            // Above 1e10 it is in milliseconds.
            let at = if at > 10_000_000_000.0 {
                (at / 1000.0).round()
            } else {
                at
            };
            Some((at - now / 1000.0).round().max(0.0))
        });
    let seconds = number(either(raw, "limit_window_seconds", "windowSeconds"));
    let minutes = number(either(raw, "window_minutes", "windowMinutes"))
        .or_else(|| seconds.map(|seconds| seconds / 60.0));
    let empty = used_percent.is_none() && reset_after.is_none() && minutes.is_none();
    (!empty).then_some(Window {
        used_percent,
        reset_after,
        minutes,
    })
}

/// Windows are told apart by their length (±5%) before their position: the provider swaps
/// them.
fn classify(windows: [Option<Window>; 2]) -> [Option<Window>; 2] {
    let lengths = [5.0 * 60.0, 7.0 * 24.0 * 60.0];
    let mut slots: [Option<Window>; 2] = [None, None];
    let mut unassigned = Vec::new();
    for (position, window) in windows.into_iter().enumerate() {
        let Some(window) = window else { continue };
        let slot = window.minutes.and_then(|minutes| {
            lengths
                .iter()
                .position(|length| minutes >= length * 0.95 && minutes <= length * 1.05)
        });
        match slot {
            Some(slot) if slots[slot].is_none() => slots[slot] = Some(window),
            _ => unassigned.push((position, window)),
        }
    }
    for (position, window) in unassigned {
        let slot = if slots[position].is_none() {
            position
        } else {
            1 - position
        };
        if slots[slot].is_none() {
            slots[slot] = Some(window);
        }
    }
    slots
}

pub fn parse_codex(payload: &Value) -> Option<Usage> {
    let limit = &payload["rate_limit"];
    let now = now_ms() as f64;
    let primary = window(either(limit, "primary_window", "primaryWindow"), now);
    let secondary = window(either(limit, "secondary_window", "secondaryWindow"), now);
    if primary.is_none() && secondary.is_none() {
        return None;
    }
    let names = [("session", "Session"), ("weekly", "Weekly")];
    let quotas = names
        .into_iter()
        .zip(classify([primary, secondary]))
        .filter_map(|((id, label), window)| {
            let window = window?;
            Some(window_quota(
                id,
                label,
                window.used_percent,
                None,
                window.reset_after,
                window.minutes,
            ))
        })
        .collect();
    let plan = match either(payload, "plan_type", "planType") {
        Value::String(plan) if !plan.is_empty() => Some(plan.clone()),
        value @ Value::Number(_) => nerve_compat::json::stringify(value).ok(),
        _ => None,
    };
    Some(usage(UsageProvider::OpenaiCodex, quotas, plan))
}

/// The account header of the usage endpoint. It is a flat claim here, unlike the nested one
/// used elsewhere.
pub(super) fn codex_account_id(token: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let claims: Value = serde_json::from_str(&text::decode_utf8(&base64::decode(payload))).ok()?;
    let claim = [
        "https://api.openai.com/auth.chatgpt_account_id",
        "chatgpt_account_id",
        "account_id",
    ]
    .into_iter()
    .map(|name| &claims[name])
    .find(|value| !value.is_null())?;
    match claim {
        Value::String(id) if !id.is_empty() => Some(id.clone()),
        value @ Value::Number(_) => nerve_compat::json::stringify(value).ok(),
        _ => None,
    }
}

/// `api.github.com`, or `api.<host>` of a GitHub Enterprise sign-in.
pub fn copilot_api_host(enterprise_url: Option<&str>) -> String {
    let fallback = || "api.github.com".to_owned();
    let raw = text::trim(enterprise_url.unwrap_or_default());
    if raw.is_empty() {
        return fallback();
    }
    let has_scheme = raw.split_once("://").is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    let url = if has_scheme {
        Url::parse(raw)
    } else {
        Url::parse(&format!("https://{raw}"))
    };
    let Some(host) = url
        .ok()
        .and_then(|url| url.host_str().map(text::to_lower_case))
    else {
        return fallback();
    };
    match host.as_str() {
        "" | "github.com" | "api.github.com" => fallback(),
        host if host.starts_with("api.") => host.to_owned(),
        host => format!("api.{host}"),
    }
}

fn plan_label(user: &Value) -> Option<String> {
    let label = match user["access_type_sku"].as_str() {
        Some("free_limited_copilot") => "Free",
        Some("free_educational_quota") => "Student",
        _ => match user["copilot_plan"].as_str().unwrap_or_default() {
            "individual" => "Pro",
            "individual_pro" => "Pro+",
            "individual_max" => "Max",
            "individual_edu" => "Student",
            "business" => "Business",
            "enterprise" => "Enterprise",
            other => return (!other.is_empty()).then(|| other.to_owned()),
        },
    };
    Some(label.to_owned())
}

type Name = (&'static str, &'static str, &'static str);

fn count_quota((id, label, unit): Name, resets_at: Option<String>) -> Quota {
    Quota {
        id: id.to_owned(),
        label: label.to_owned(),
        unit: Some(unit.to_owned()),
        resets_at,
        ..Quota::default()
    }
}

/// One entry of `quota_snapshots`, read as VS Code reads it. `None` without an allocation.
fn snapshot(raw: &Value, name: Name, account_reset: Option<String>) -> Option<Quota> {
    let entitlement = number(&raw["entitlement"]);
    let unlimited = raw["unlimited"] == true;
    if !unlimited && entitlement == Some(0.0) {
        return None;
    }
    let reset_at = number(&raw["quota_reset_at"]).filter(|seconds| *seconds != 0.0);
    let resets_at = match reset_at {
        Some(seconds) => iso(seconds * 1000.0),
        None => account_reset,
    };
    let mut quota = count_quota(name, resets_at);
    if unlimited {
        // A pooled organization seat: nothing to measure against, only consumption.
        quota.unlimited = Some(true);
        quota.used = number(&raw["credits_used"])
            .filter(|used| *used >= 0.0)
            .map(Some);
        quota.exhausted = (raw["has_quota"] == false).then_some(true);
        return Some(quota);
    }
    let overage_used = number(&raw["overage_count"]);
    let overage =
        (raw["overage_permitted"].is_boolean() || overage_used.is_some()).then(|| Overage {
            permitted: raw["overage_permitted"] == true,
            used: overage_used.unwrap_or(0.0),
        });
    let remaining = number(either(raw, "quota_remaining", "remaining"));
    let limit = entitlement.filter(|limit| *limit > 0.0);
    let mut used_percent =
        number(&raw["percent_remaining"]).map(|left| (100.0 - left).clamp(0.0, 100.0));
    let mut used = None;
    if let Some(limit) = limit {
        used = remaining
            .map(|remaining| (limit - remaining).max(0.0))
            .or_else(|| used_percent.map(|percent| limit * percent / 100.0));
        used_percent =
            used_percent.or_else(|| used.map(|used| (used / limit * 100.0).clamp(0.0, 100.0)));
    }
    if used_percent.is_none() && used.is_none() {
        return None;
    }
    quota.used_percent = used_percent;
    quota.used = Some(used);
    quota.limit = Some(limit);
    quota.overage = overage;
    Some(quota)
}

/// Copilot Free's older shape: a monthly chat allowance and what is left.
fn legacy_chat(user: &Value, name: Name, resets_at: Option<String>) -> Option<Quota> {
    let limit = number(&user["monthly_quotas"]["chat"]).filter(|limit| *limit > 0.0)?;
    let remaining = number(&user["limited_user_quotas"]["chat"])?;
    let used = (limit - remaining).max(0.0);
    let mut quota = count_quota(name, resets_at);
    quota.used_percent = Some((used / limit * 100.0).clamp(0.0, 100.0));
    quota.used = Some(Some(used));
    quota.limit = Some(Some(limit));
    Some(quota)
}

/// Completions are ignored (Nerve has none) and so is unlimited chat: chat is billed in
/// credits, which the premium snapshot reports.
pub fn parse_copilot(payload: &Value) -> Option<Usage> {
    if !payload.is_object() {
        return None;
    }
    let token_based = payload["token_based_billing"] == true;
    let account_reset = iso_date(&payload["quota_reset_date_utc"])
        .or_else(|| iso_date(&payload["quota_reset_date"]));
    let credits: Name = if token_based {
        ("credits", "AI credits", "credits")
    } else {
        ("requests", "Premium requests", "requests")
    };
    let chat_name: Name = ("chat", "Chat messages", "messages");
    let snapshots = &payload["quota_snapshots"];
    let premium = &snapshots["premium_interactions"];
    let chat = &snapshots["chat"];
    let mut quotas = Vec::new();
    if premium.is_object() {
        quotas.extend(snapshot(premium, credits, account_reset.clone()));
    }
    if chat.is_object() {
        if chat["unlimited"] != true {
            // With token billing a capped chat snapshot is the plan's credit allowance.
            let name = if token_based { credits } else { chat_name };
            if !quotas.iter().any(|quota: &Quota| quota.id == name.0) {
                quotas.extend(snapshot(chat, name, account_reset.clone()));
            }
        }
    } else {
        let reset = iso_date(&payload["limited_user_reset_date"]).or(account_reset);
        quotas.extend(legacy_chat(payload, chat_name, reset));
    }
    (!quotas.is_empty()).then(|| usage(UsageProvider::GithubCopilot, quotas, plan_label(payload)))
}

#[cfg(test)]
#[path = "tests/parse.rs"]
mod tests;
