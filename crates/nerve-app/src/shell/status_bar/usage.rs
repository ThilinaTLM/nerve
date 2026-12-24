//! Presentation of subscription quotas for the status bar's usage chip and
//! popover (the web app's `usage-display.ts`, `usage-trigger-selection.ts`,
//! `subscription-usage-entries.ts` and ui-kit's `display/usage.ts`). Time
//! windows (Anthropic, Codex) show a percentage and a countdown; count
//! allowances (Copilot) add used/limit, a reset date and overage; unlimited
//! quotas collapse into one summary line.

use chrono::{DateTime, Utc};
use nerve_client::contracts::{
    UsageSubscriptionUpdatedNotice as Usage, UsageSubscriptionUpdatedNoticeProvider as Provider,
    UsageSubscriptionUpdatedNoticeQuotasItem as Quota,
};

/// The chip and popover list providers in this order.
pub const PROVIDER_ORDER: [Provider; 3] = [
    Provider::Anthropic,
    Provider::OpenaiCodex,
    Provider::GithubCopilot,
];

/// The provider id models use (`ModelRef::provider`).
pub fn provider_key(provider: Provider) -> &'static str {
    match provider {
        Provider::Anthropic => "anthropic",
        Provider::OpenaiCodex => "openai-codex",
        Provider::GithubCopilot => "github-copilot",
    }
}

pub fn provider_label(provider: Provider) -> &'static str {
    match provider {
        Provider::Anthropic => "Anthropic",
        Provider::OpenaiCodex => "Codex",
        Provider::GithubCopilot => "Copilot",
    }
}

/// One provider row: its snapshot, if any, and whether the active composer's
/// model uses it.
pub struct Entry<'a> {
    pub provider: Provider,
    pub usage: Option<&'a Usage>,
    pub active: bool,
}

/// Providers with a snapshot, plus the selected one so its chip stays visible.
pub fn entries<'a>(
    usage: impl Fn(Provider) -> Option<&'a Usage>,
    selected_provider: Option<&str>,
) -> Vec<Entry<'a>> {
    PROVIDER_ORDER
        .iter()
        .map(|&provider| Entry {
            provider,
            usage: usage(provider),
            active: selected_provider == Some(provider_key(provider)),
        })
        .filter(|entry| entry.usage.is_some() || entry.active)
        .collect()
}

/// The chip's provider: the active one even without data, else the first
/// with quotas.
pub fn trigger_entry<'a, 'b>(entries: &'b [Entry<'a>]) -> Option<&'b Entry<'a>> {
    entries.iter().find(|e| e.active).or_else(|| {
        entries
            .iter()
            .find(|e| e.usage.is_some_and(|u| !u.quotas.is_empty()))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeterTone {
    Success,
    Warning,
    Destructive,
}

/// A quota rendered as a meter row.
pub struct DisplayMeter<'a> {
    pub quota: &'a Quota,
    pub label: String,
    /// Chip prefix for time windows (S, W); count quotas have none.
    pub abbreviation: Option<String>,
}

const WINDOW_PERIODS: [(f64, &str, &str); 5] = [
    (5. * 60., "Session", "S"),
    (24. * 60., "Daily", "D"),
    (7. * 24. * 60., "Weekly", "W"),
    (30. * 24. * 60., "Monthly", "M"),
    (365. * 24. * 60., "Annual", "A"),
];

/// Label and abbreviation of a rate-limit window from its duration (5%
/// tolerance), else the fallback.
pub fn window_display(window_minutes: Option<f64>, label: &str) -> (String, String) {
    let fallback = || {
        let abbreviation = label
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default();
        (label.to_string(), abbreviation)
    };
    let Some(minutes) = window_minutes.filter(|m| m.is_finite()) else {
        return fallback();
    };
    WINDOW_PERIODS
        .iter()
        .find(|(expected, ..)| minutes >= expected * 0.95 && minutes <= expected * 1.05)
        .map(|(_, label, abbreviation)| (label.to_string(), abbreviation.to_string()))
        .unwrap_or_else(fallback)
}

fn is_count(quota: &Quota) -> bool {
    quota.limit.flatten().is_some()
}

fn unlimited(quota: &Quota) -> bool {
    quota.unlimited == Some(true)
}

/// Quotas with a cap, in provider order.
pub fn quota_meters(usage: Option<&Usage>) -> Vec<DisplayMeter<'_>> {
    let Some(usage) = usage else {
        return Vec::new();
    };
    usage
        .quotas
        .iter()
        .filter(|q| !unlimited(q))
        .map(|quota| {
            if is_count(quota) {
                DisplayMeter {
                    quota,
                    label: quota.label.clone(),
                    abbreviation: None,
                }
            } else {
                let (label, abbreviation) = window_display(quota.window_minutes, &quota.label);
                DisplayMeter {
                    quota,
                    label,
                    abbreviation: Some(abbreviation),
                }
            }
        })
        .collect()
}

/// The chip's meters: every time window (session and weekly) and only the
/// plan's primary count allowance. Compact keeps whichever is closest to
/// its limit.
pub fn trigger_meters(usage: Option<&Usage>, compact: bool) -> Vec<DisplayMeter<'_>> {
    let all = quota_meters(usage);
    let (windows, counts): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|m| m.abbreviation.is_some());
    let mut meters = windows;
    meters.extend(counts.into_iter().take(1));
    if !compact || meters.len() <= 1 {
        return meters;
    }
    let worst = meters.iter().enumerate().fold(0, |worst, (ix, m)| {
        let used = |m: &DisplayMeter| m.quota.used_percent.unwrap_or(0.);
        if used(m) > used(&meters[worst]) {
            ix
        } else {
            worst
        }
    });
    vec![meters.swap_remove(worst)]
}

/// Uncapped quotas that still report consumption (pooled organization credits).
pub fn consumption_quotas(usage: Option<&Usage>) -> Vec<&Quota> {
    usage
        .map(|u| {
            u.quotas
                .iter()
                .filter(|q| {
                    unlimited(q) && (q.used.flatten().is_some() || q.exhausted == Some(true))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// "AI credits unlimited" for uncapped quotas without consumption.
pub fn unlimited_summary(usage: Option<&Usage>) -> Option<String> {
    let labels: Vec<&str> = usage?
        .quotas
        .iter()
        .filter(|q| unlimited(q) && q.used.flatten().is_none() && q.exhausted != Some(true))
        .map(|q| q.label.as_str())
        .collect();
    let list = match labels.as_slice() {
        [] => return None,
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    Some(format!("{list} unlimited"))
}

/// A whole number with thousands separators ("1,500").
pub fn format_count(value: f64) -> String {
    let rounded = value.round();
    let digits = format!("{}", rounded.abs() as u64);
    let mut out = String::new();
    for (ix, ch) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if rounded < 0. { format!("-{out}") } else { out }
}

pub fn percent_label(value: Option<f64>) -> String {
    value.map_or("—".to_string(), |v| format!("{}%", v.round() as i64))
}

/// Compact days, hours and minutes ("2d 12h 42m", "0m").
pub fn format_duration_minutes(total_minutes: f64) -> Option<String> {
    if !total_minutes.is_finite() || total_minutes < 0. {
        return None;
    }
    let whole = total_minutes.floor() as u64;
    if whole == 0 {
        return Some("0m".to_string());
    }
    let (days, hours, minutes) = (whole / 1440, whole % 1440 / 60, whole % 60);
    let parts: Vec<String> = [(days, "d"), (hours, "h"), (minutes, "m")]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, unit)| format!("{n}{unit}"))
        .collect();
    Some(parts.join(" "))
}

fn countdown_ms(diff_ms: i64) -> Option<String> {
    (diff_ms > 0)
        .then(|| format_duration_minutes((diff_ms / 60_000) as f64))
        .flatten()
}

fn parse_time(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// Compact countdown to the quota's reset, e.g. "2h 14m" or "16d 3h".
pub fn reset_countdown(quota: &Quota, now: DateTime<Utc>) -> Option<String> {
    quota
        .resets_at
        .as_deref()
        .and_then(parse_time)
        .and_then(|at| countdown_ms((at - now).num_milliseconds()))
        .or_else(|| {
            quota
                .reset_after_seconds
                .filter(|s| *s > 0.)
                .and_then(|s| countdown_ms((s * 1000.) as i64))
        })
}

/// Chip countdown: monthly allowances only need whole days.
pub fn reset_short(quota: &Quota, now: DateTime<Utc>) -> Option<String> {
    let countdown = reset_countdown(quota, now)?;
    if !is_count(quota) {
        return Some(countdown);
    }
    let days = countdown.split(' ').next().filter(|p| p.ends_with('d'));
    Some(days.map_or(countdown.clone(), str::to_string))
}

fn reset_date(quota: &Quota) -> Option<String> {
    let at = parse_time(quota.resets_at.as_deref()?)?;
    Some(at.format("%b %-d").to_string())
}

fn overage_used(quota: &Quota) -> f64 {
    quota.overage.as_ref().map_or(0., |o| o.used)
}

fn limit_reached(quota: &Quota) -> bool {
    quota.exhausted == Some(true)
        || quota.used_percent.is_some_and(|p| p >= 100.)
        || overage_used(quota) > 0.
}

pub fn meter_tone(quota: &Quota) -> MeterTone {
    // Paid additional usage keeps working past the allowance: warn, don't alarm.
    if limit_reached(quota) {
        return if quota.overage.as_ref().is_some_and(|o| o.permitted) {
            MeterTone::Warning
        } else {
            MeterTone::Destructive
        };
    }
    match quota.used_percent {
        Some(p) if p > 90. => MeterTone::Destructive,
        Some(p) if p > 70. => MeterTone::Warning,
        _ => MeterTone::Success,
    }
}

/// Meter headline: "960 / 1,500" for allowances, "42%" for time windows.
pub fn meter_value(quota: &Quota) -> String {
    match (quota.limit.flatten(), quota.used.flatten()) {
        (Some(limit), Some(used)) => format!("{} / {}", format_count(used), format_count(limit)),
        _ => percent_label(quota.used_percent),
    }
}

/// Muted line under a meter or consumption row.
pub fn quota_caption(quota: &Quota, now: DateTime<Utc>) -> Option<String> {
    let countdown = reset_countdown(quota, now);
    if !is_count(quota) && !unlimited(quota) {
        return countdown.map(|c| format!("resets in {c}"));
    }
    let resets = reset_date(quota).map(|d| format!("resets {d}"));
    let status = if unlimited(quota) {
        Some(if quota.exhausted == Some(true) {
            "Organization limit reached".to_string()
        } else {
            "Included with your organization's plan".to_string()
        })
    } else if overage_used(quota) > 0. {
        let parts = [
            Some(format!("+{}", format_count(overage_used(quota)))),
            quota.unit.clone(),
            Some("billed as additional usage".to_string()),
        ];
        Some(parts.into_iter().flatten().collect::<Vec<_>>().join(" "))
    } else if limit_reached(quota) {
        Some(if quota.overage.as_ref().is_some_and(|o| o.permitted) {
            "Allowance used · additional usage is billed".to_string()
        } else {
            "Limit reached".to_string()
        })
    } else if let (Some(limit), Some(used)) = (quota.limit.flatten(), quota.used.flatten()) {
        Some(format!("{} left", format_count((limit - used).max(0.))))
    } else {
        None
    };
    let line: Vec<String> = [status, resets].into_iter().flatten().collect();
    (!line.is_empty()).then(|| line.join(" · "))
}

/// Consumption headline for an uncapped quota, e.g. "343 credits used".
pub fn consumption_value(quota: &Quota) -> String {
    match quota.used.flatten() {
        None => "—".to_string(),
        Some(used) => match &quota.unit {
            Some(unit) => format!("{} {unit} used", format_count(used)),
            None => format!("{} used", format_count(used)),
        },
    }
}

/// Chip text for an uncapped quota: "343 cr", or "limit reached".
pub fn consumption_chip_value(quota: &Quota) -> String {
    if quota.exhausted == Some(true) {
        return "limit reached".to_string();
    }
    match quota.used.flatten() {
        None => "included".to_string(),
        Some(used) => {
            let unit = if quota.unit.as_deref() == Some("credits") {
                " cr"
            } else {
                ""
            };
            format!("{}{unit}", format_count(used))
        }
    }
}

/// The chip's tooltip: one line per provider ("Anthropic — session 26% / weekly 76%").
pub fn chip_title(entries: &[Entry]) -> String {
    entries
        .iter()
        .map(|entry| {
            let mut details: Vec<String> = quota_meters(entry.usage)
                .iter()
                .map(|m| {
                    format!(
                        "{} {}",
                        m.label.to_lowercase(),
                        percent_label(m.quota.used_percent)
                    )
                })
                .collect();
            details.extend(
                consumption_quotas(entry.usage)
                    .iter()
                    .map(|q| format!("{} {}", q.label, consumption_value(q))),
            );
            let details = if details.is_empty() {
                "No data".to_string()
            } else {
                details.join(" / ")
            };
            format!("{} — {details}", provider_label(entry.provider))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The newest `updatedAt` of the snapshots, in local time ("05:47 PM").
pub fn last_updated(entries: &[Entry]) -> Option<String> {
    let newest = entries
        .iter()
        .filter_map(|e| parse_time(&e.usage?.updated_at))
        .max()?;
    Some(
        newest
            .with_timezone(&chrono::Local)
            .format("%I:%M %p")
            .to_string(),
    )
}

#[cfg(test)]
#[path = "tests/usage.rs"]
mod tests;
