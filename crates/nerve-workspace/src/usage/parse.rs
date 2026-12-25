//! Normalizes the providers' usage payloads.

use base64::Engine as _;
use nerve_compat::{date, number};
use nerve_contracts::SubscriptionUsageProvider;
use serde_json::{Map, Value, json};

use super::SubscriptionUsage;
use crate::launches::logs::now_iso;

const SESSION_MINUTES: f64 = 5.0 * 60.0;
const WEEKLY_MINUTES: f64 = 7.0 * 24.0 * 60.0;

pub(super) fn response(
    provider: SubscriptionUsageProvider,
    body: &str,
    now: i64,
) -> Option<SubscriptionUsage> {
    let payload: Value = serde_json::from_str(body).ok()?;
    match provider {
        SubscriptionUsageProvider::Anthropic => parse_anthropic(&payload),
        SubscriptionUsageProvider::OpenaiCodex => parse_codex(&payload, now),
        SubscriptionUsageProvider::GithubCopilot => parse_copilot(&payload),
    }
}

fn number_value(value: &Value) -> Option<f64> {
    let parsed = match value {
        Value::Number(value) => value.as_f64()?,
        Value::String(value) if !value.trim().is_empty() => number::parse_number(value),
        _ => return None,
    };
    parsed.is_finite().then_some(parsed)
}

fn iso_date(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    if text.is_empty() {
        return None;
    }
    date::to_iso_string(date::parse(text)?.epoch_ms(0))
}

/// The first of two spellings that is present.
fn either<'a>(value: &'a Value, first: &str, second: &str) -> &'a Value {
    match &value[first] {
        Value::Null => &value[second],
        found => found,
    }
}

fn snapshot(
    provider: SubscriptionUsageProvider,
    quotas: Vec<Value>,
    plan: Option<String>,
) -> Option<SubscriptionUsage> {
    serde_json::from_value(json!({
        "provider": provider,
        "quotas": quotas,
        "planType": plan,
        "updatedAt": now_iso(),
    }))
    .ok()
}

/// A time-window quota without counts.
fn window_quota(id: &str, label: &str, window: &Window) -> Value {
    json!({
        "id": id,
        "label": label,
        "usedPercent": window.used_percent,
        "resetsAt": window.resets_at,
        "resetAfterSeconds": window.reset_after_seconds,
        "windowMinutes": window.window_minutes,
    })
}

#[derive(Default)]
struct Window {
    used_percent: Option<f64>,
    resets_at: Option<String>,
    reset_after_seconds: Option<f64>,
    window_minutes: Option<f64>,
}

pub fn parse_anthropic(payload: &Value) -> Option<SubscriptionUsage> {
    let quota = |id: &str, label: &str, minutes: f64, raw: &Value| {
        let window = Window {
            used_percent: number_value(&raw["utilization"]),
            resets_at: iso_date(&raw["resets_at"]),
            reset_after_seconds: None,
            window_minutes: Some(minutes),
        };
        (window.used_percent.is_some() || window.resets_at.is_some())
            .then(|| window_quota(id, label, &window))
    };
    let quotas: Vec<Value> = [
        quota("session", "Session", SESSION_MINUTES, &payload["five_hour"]),
        quota("weekly", "Weekly", WEEKLY_MINUTES, &payload["seven_day"]),
    ]
    .into_iter()
    .flatten()
    .collect();
    if quotas.is_empty() {
        return None;
    }
    snapshot(SubscriptionUsageProvider::Anthropic, quotas, None)
}

fn codex_window(window: &Value, now: i64) -> Option<Window> {
    if !window.is_object() {
        return None;
    }
    let used_percent = number_value(either(window, "used_percent", "usedPercent"));
    let reset_after_seconds =
        number_value(either(window, "reset_after_seconds", "resetAfterSeconds")).or_else(|| {
            let at = number_value(either(window, "reset_at", "resetAt"))?;
            // Seconds, unless the value can only be milliseconds.
            let at = if at > 10_000_000_000.0 {
                number::math_round(at / 1000.0)
            } else {
                at
            };
            Some(number::math_round(at - now as f64 / 1000.0).max(0.0))
        });
    let limit_seconds = number_value(either(window, "limit_window_seconds", "windowSeconds"));
    let window_minutes = number_value(either(window, "window_minutes", "windowMinutes"))
        .or_else(|| limit_seconds.map(|seconds| seconds / 60.0));
    let empty = used_percent.is_none() && reset_after_seconds.is_none() && window_minutes.is_none();
    (!empty).then_some(Window {
        used_percent,
        resets_at: None,
        reset_after_seconds,
        window_minutes,
    })
}

fn about(minutes: Option<f64>, expected: f64) -> bool {
    minutes.is_some_and(|m| m >= expected * 0.95 && m <= expected * 1.05)
}

pub fn parse_codex(payload: &Value, now: i64) -> Option<SubscriptionUsage> {
    if !payload.is_object() {
        return None;
    }
    let limits = &payload["rate_limit"];
    let primary = codex_window(either(limits, "primary_window", "primaryWindow"), now);
    let secondary = codex_window(either(limits, "secondary_window", "secondaryWindow"), now);
    if primary.is_none() && secondary.is_none() {
        return None;
    }
    // Windows are told apart by their length before the provider's position.
    let (mut session, mut weekly) = (None, None);
    let mut unassigned = Vec::new();
    for (window, falls_back_to_session) in [(primary, true), (secondary, false)] {
        let Some(window) = window else {
            continue;
        };
        if about(window.window_minutes, SESSION_MINUTES) && session.is_none() {
            session = Some(window);
        } else if about(window.window_minutes, WEEKLY_MINUTES) && weekly.is_none() {
            weekly = Some(window);
        } else {
            unassigned.push((window, falls_back_to_session));
        }
    }
    for (window, falls_back_to_session) in unassigned {
        if falls_back_to_session && session.is_none() {
            session = Some(window);
        } else if !falls_back_to_session && weekly.is_none() {
            weekly = Some(window);
        } else if session.is_none() {
            session = Some(window);
        } else if weekly.is_none() {
            weekly = Some(window);
        }
    }
    let mut quotas = Vec::new();
    if let Some(window) = &session {
        quotas.push(window_quota("session", "Session", window));
    }
    if let Some(window) = &weekly {
        quotas.push(window_quota("weekly", "Weekly", window));
    }
    let plan = match either(payload, "plan_type", "planType") {
        Value::String(plan) if !plan.is_empty() => Some(plan.clone()),
        Value::Number(plan) => plan.as_f64().map(number::to_js_string),
        _ => None,
    };
    snapshot(SubscriptionUsageProvider::OpenaiCodex, quotas, plan)
}

/// The account a Codex access token belongs to.
pub(super) fn codex_account_id(token: &str) -> Option<String> {
    let segment = token.split('.').nth(1)?.replace('+', "-").replace('/', "_");
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(segment.trim_end_matches('='))
        .ok()?;
    let claims: Value = serde_json::from_slice(&bytes).ok()?;
    let claim = [
        "https://api.openai.com/auth.chatgpt_account_id",
        "chatgpt_account_id",
        "account_id",
    ]
    .iter()
    .map(|name| &claims[*name])
    .find(|value| !value.is_null())?;
    match claim {
        Value::String(id) if !id.is_empty() => Some(id.clone()),
        Value::Number(id) => id.as_f64().map(number::to_js_string),
        _ => None,
    }
}

/// `api.github.com`, or `api.<host>` for GitHub Enterprise sign-ins.
pub fn copilot_api_host(enterprise_url: Option<&str>) -> String {
    const PUBLIC: &str = "api.github.com";
    let raw = enterprise_url.unwrap_or_default().trim();
    if raw.is_empty() {
        return PUBLIC.to_owned();
    }
    let with_scheme = if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    };
    let host = reqwest::Url::parse(&with_scheme)
        .ok()
        .and_then(|url| url.host_str().map(str::to_lowercase));
    match host {
        Some(host) if host != "github.com" && host != PUBLIC => {
            if host.starts_with("api.") {
                host
            } else {
                format!("api.{host}")
            }
        }
        _ => PUBLIC.to_owned(),
    }
}

fn clamp_percent(value: f64) -> f64 {
    value.clamp(0.0, 100.0)
}

fn plan_label(user: &Value) -> Option<String> {
    match user["access_type_sku"].as_str() {
        Some("free_limited_copilot") => return Some("Free".to_owned()),
        Some("free_educational_quota") => return Some("Student".to_owned()),
        _ => {}
    }
    let plan = user["copilot_plan"].as_str().unwrap_or_default();
    let label = match plan {
        "individual" => "Pro",
        "individual_pro" => "Pro+",
        "individual_max" => "Max",
        "individual_edu" => "Student",
        "business" => "Business",
        "enterprise" => "Enterprise",
        other => other,
    };
    (!label.is_empty()).then(|| label.to_owned())
}

#[derive(Clone, Copy)]
struct Name {
    id: &'static str,
    label: &'static str,
    unit: &'static str,
}

fn quota_base(name: Name, resets_at: Option<String>) -> Map<String, Value> {
    let value = json!({
        "id": name.id,
        "label": name.label,
        "unit": name.unit,
        "resetsAt": resets_at,
        "resetAfterSeconds": null,
        "windowMinutes": null,
    });
    value.as_object().cloned().unwrap_or_default()
}

/// One `quota_snapshots` entry, read as VS Code reads it. `None` without an allocation.
fn snapshot_quota(raw: &Value, name: Name, account_reset: &Option<String>) -> Option<Value> {
    let entitlement = number_value(&raw["entitlement"]);
    let unlimited = raw["unlimited"] == Value::Bool(true);
    if !unlimited && entitlement == Some(0.0) {
        return None;
    }
    let resets_at = match number_value(&raw["quota_reset_at"]).filter(|at| *at != 0.0) {
        Some(at) => date::to_iso_string((at * 1000.0) as i64),
        None => account_reset.clone(),
    };
    let mut quota = quota_base(name, resets_at);
    if unlimited {
        // Pooled organization seats without a budget: only consumption is known.
        quota.insert("usedPercent".into(), Value::Null);
        quota.insert("unlimited".into(), true.into());
        if let Some(used) = number_value(&raw["credits_used"]).filter(|used| *used >= 0.0) {
            quota.insert("used".into(), used.into());
        }
        if raw["has_quota"] == Value::Bool(false) {
            quota.insert("exhausted".into(), true.into());
        }
        return Some(quota.into());
    }
    let remaining = number_value(either(raw, "quota_remaining", "remaining"));
    let limit = entitlement.filter(|limit| *limit > 0.0);
    let mut used_percent =
        number_value(&raw["percent_remaining"]).map(|left| clamp_percent(100.0 - left));
    let mut used = None;
    if let Some(limit) = limit {
        used = match (remaining, used_percent) {
            (Some(remaining), _) => Some((limit - remaining).max(0.0)),
            (None, Some(percent)) => Some(limit * percent / 100.0),
            (None, None) => None,
        };
        if used_percent.is_none() {
            used_percent = used.map(|used| clamp_percent(used / limit * 100.0));
        }
    }
    if used_percent.is_none() && used.is_none() {
        return None;
    }
    quota.insert("usedPercent".into(), json!(used_percent));
    quota.insert("used".into(), json!(used));
    quota.insert("limit".into(), json!(limit));
    let overage_used = number_value(&raw["overage_count"]);
    if raw["overage_permitted"].is_boolean() || overage_used.is_some() {
        quota.insert(
            "overage".into(),
            json!({
                "permitted": raw["overage_permitted"] == Value::Bool(true),
                "used": overage_used.unwrap_or(0.0),
            }),
        );
    }
    Some(quota.into())
}

/// Copilot Free's legacy shape: the monthly chat allowance and what is left.
fn legacy_chat_quota(user: &Value, name: Name, resets_at: Option<String>) -> Option<Value> {
    let limit = number_value(&user["monthly_quotas"]["chat"]).filter(|limit| *limit > 0.0)?;
    let remaining = number_value(&user["limited_user_quotas"]["chat"])?;
    let used = (limit - remaining).max(0.0);
    let mut quota = quota_base(name, resets_at);
    quota.insert(
        "usedPercent".into(),
        clamp_percent(used / limit * 100.0).into(),
    );
    quota.insert("used".into(), used.into());
    quota.insert("limit".into(), limit.into());
    Some(quota.into())
}

/// A `copilot_internal/user` payload. Completion quotas are left out (Nerve has no
/// inline completions), and so is unlimited chat.
pub fn parse_copilot(user: &Value) -> Option<SubscriptionUsage> {
    if !user.is_object() {
        return None;
    }
    let token_based = user["token_based_billing"] == Value::Bool(true);
    let account_reset =
        iso_date(&user["quota_reset_date_utc"]).or_else(|| iso_date(&user["quota_reset_date"]));
    let credits = if token_based {
        Name {
            id: "credits",
            label: "AI credits",
            unit: "credits",
        }
    } else {
        Name {
            id: "requests",
            label: "Premium requests",
            unit: "requests",
        }
    };
    let messages = Name {
        id: "chat",
        label: "Chat messages",
        unit: "messages",
    };
    let premium = &user["quota_snapshots"]["premium_interactions"];
    let chat = &user["quota_snapshots"]["chat"];
    let mut quotas = Vec::new();
    if premium.is_object() {
        quotas.extend(snapshot_quota(premium, credits, &account_reset));
    }
    if chat.is_object() && chat["unlimited"] != Value::Bool(true) {
        // Under token billing a capped chat snapshot (Free) is the credit allowance.
        let name = if token_based { credits } else { messages };
        if !quotas.iter().any(|quota| quota["id"] == name.id) {
            quotas.extend(snapshot_quota(chat, name, &account_reset));
        }
    }
    if !chat.is_object() {
        let resets_at = iso_date(&user["limited_user_reset_date"]).or(account_reset);
        quotas.extend(legacy_chat_quota(user, messages, resets_at));
    }
    if quotas.is_empty() {
        return None;
    }
    snapshot(
        SubscriptionUsageProvider::GithubCopilot,
        quotas,
        plan_label(user),
    )
}
