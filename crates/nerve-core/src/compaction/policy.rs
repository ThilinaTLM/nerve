//! When to compact and how much to keep, from the model window and the user's settings.

use serde_json::Value;

/// The recent history that stays verbatim, when the window allows it.
const KEEP_RECENT_TOKENS: u64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub enabled: bool,
    pub context_window: u64,
    pub threshold_tokens: u64,
    pub keep_recent_tokens: u64,
    pub summary_reserve_tokens: u64,
}

/// `settings` are `AutoCompactionSettings`.
pub fn derive(context_window: f64, settings: &Value) -> Policy {
    let window = if context_window.is_finite() {
        context_window.floor().max(0.0) as u64
    } else {
        0
    };
    let enabled = settings["auto"].as_bool().unwrap_or(true);
    let percent = match settings["profile"].as_str() {
        Some("aggressive") => 70.0,
        Some("conservative") => 90.0,
        Some("custom") => settings["customTriggerPercent"]
            .as_f64()
            .unwrap_or(80.0)
            .floor()
            .clamp(60.0, 90.0),
        _ => 80.0,
    };
    if window == 0 {
        return Policy {
            enabled,
            context_window: 0,
            threshold_tokens: 0,
            keep_recent_tokens: 0,
            summary_reserve_tokens: 0,
        };
    }
    // Whichever trigger comes first wins: the percent of the window or the absolute limit.
    let mut threshold = (window as f64 * (percent / 100.0)).floor() as u64;
    if let Some(limit) = settings["triggerTokenLimit"].as_f64() {
        threshold = threshold.min(limit as u64);
    }
    let reserve = ((window as f64 * 0.08).floor() as u64)
        .max(1_024.min(window))
        .min(16_384.min(window));
    let headroom = ((window as f64 * 0.1).floor() as u64)
        .max(1_024)
        .min(window);
    Policy {
        enabled,
        context_window: window,
        threshold_tokens: threshold,
        keep_recent_tokens: KEEP_RECENT_TOKENS
            .min(threshold.saturating_sub(reserve).saturating_sub(headroom)),
        summary_reserve_tokens: reserve,
    }
}

pub fn should_compact(tokens: u64, model: &Value, settings: &Value) -> bool {
    let policy = derive(model["contextWindow"].as_f64().unwrap_or(0.0), settings);
    policy.enabled && policy.threshold_tokens > 0 && tokens >= policy.threshold_tokens
}
