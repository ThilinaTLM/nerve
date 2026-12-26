use super::*;
use chrono::TimeZone;
use serde_json::{Value, json};

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap()
}

fn quota(extra: Value) -> Value {
    let mut base = json!({
        "id": "session", "label": "Session", "usedPercent": 26.0,
        "resetsAt": null, "resetAfterSeconds": null, "windowMinutes": 300.0,
    });
    base.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    base
}

fn usage(provider: &str, quotas: Vec<Value>) -> Usage {
    serde_json::from_value(json!({
        "provider": provider, "quotas": quotas, "updatedAt": "2026-01-01T11:59:00Z",
    }))
    .expect("usage")
}

fn one(extra: Value) -> Quota {
    serde_json::from_value(quota(extra)).expect("quota")
}

#[test]
fn windows_are_named_by_duration() {
    assert_eq!(
        window_display(Some(10_080.), "Secondary"),
        ("Weekly".into(), "W".into())
    );
    assert_eq!(
        window_display(Some(290.), "Primary"),
        ("Session".into(), "S".into())
    );
    assert_eq!(
        window_display(None, "credits"),
        ("credits".into(), "C".into())
    );
}

#[test]
fn tone_follows_level_and_overage() {
    assert_eq!(
        meter_tone(&one(json!({"usedPercent": 70.0}))),
        MeterTone::Success
    );
    assert_eq!(
        meter_tone(&one(json!({"usedPercent": 76.0}))),
        MeterTone::Warning
    );
    assert_eq!(
        meter_tone(&one(json!({"usedPercent": 91.0}))),
        MeterTone::Destructive
    );
    let billed = one(json!({"usedPercent": 100.0, "overage": {"permitted": true, "used": 0.0}}));
    assert_eq!(meter_tone(&billed), MeterTone::Warning);
}

#[test]
fn countdowns_and_captions() {
    let window = one(json!({"resetsAt": "2026-01-01T13:12:30Z"}));
    assert_eq!(reset_countdown(&window, now()).as_deref(), Some("1h 12m"));
    assert_eq!(
        quota_caption(&window, now()).as_deref(),
        Some("resets in 1h 12m")
    );
    let relative = one(json!({"resetAfterSeconds": 2_592_000.0}));
    assert_eq!(reset_countdown(&relative, now()).as_deref(), Some("30d"));
    let past = one(json!({"resetsAt": "2025-12-31T00:00:00Z"}));
    assert_eq!(reset_countdown(&past, now()), None);

    let credits = one(json!({
        "id": "credits", "label": "AI credits", "usedPercent": 64.0, "windowMinutes": null,
        "used": 960.0, "limit": 1500.0, "unit": "credits",
        "resetsAt": "2026-01-16T15:00:00Z",
    }));
    assert_eq!(meter_value(&credits), "960 / 1,500");
    assert_eq!(reset_short(&credits, now()).as_deref(), Some("15d"));
    assert_eq!(
        quota_caption(&credits, now()).as_deref(),
        Some("540 left · resets Jan 16")
    );
}

#[test]
fn chip_shows_windows_and_the_first_allowance() {
    let u = usage(
        "github-copilot",
        vec![
            quota(
                json!({"id": "a", "label": "Premium", "windowMinutes": null, "used": 1.0, "limit": 2.0}),
            ),
            quota(
                json!({"id": "b", "label": "Other", "windowMinutes": null, "used": 1.0, "limit": 2.0}),
            ),
            quota(json!({"id": "c", "label": "Chat", "unlimited": true})),
        ],
    );
    let ids: Vec<_> = trigger_meters(Some(&u), false)
        .iter()
        .map(|m| m.quota.id.clone())
        .collect();
    assert_eq!(ids, ["a"]);
    assert_eq!(
        unlimited_summary(Some(&u)).as_deref(),
        Some("Chat unlimited")
    );

    let anthropic = usage(
        "anthropic",
        vec![
            quota(json!({})),
            quota(
                json!({"id": "weekly", "label": "Weekly", "usedPercent": 76.0, "windowMinutes": 10080.0}),
            ),
        ],
    );
    let compact = trigger_meters(Some(&anthropic), true);
    assert_eq!(compact.len(), 1);
    assert_eq!(compact[0].quota.id, "weekly");
    assert_eq!(trigger_meters(Some(&anthropic), false).len(), 2);
}

#[test]
fn active_provider_wins_even_without_data() {
    let codex = usage("openai-codex", vec![quota(json!({}))]);
    let lookup = |p: Provider| (p == Provider::OpenaiCodex).then_some(&codex);
    let list = entries(lookup, Some("anthropic"));
    assert_eq!(list.len(), 2);
    assert_eq!(trigger_entry(&list).unwrap().provider, Provider::Anthropic);
    let list = entries(lookup, Some("openrouter"));
    assert_eq!(
        trigger_entry(&list).unwrap().provider,
        Provider::OpenaiCodex
    );
    assert_eq!(chip_title(&list), "Codex — session 26%");
}

#[test]
fn counts_and_durations_format_like_the_web() {
    assert_eq!(format_count(1_234_567.), "1,234,567");
    assert_eq!(format_count(999.), "999");
    assert_eq!(
        format_duration_minutes(3_762.).as_deref(),
        Some("2d 14h 42m")
    );
    assert_eq!(format_duration_minutes(0.4).as_deref(), Some("0m"));
    assert_eq!(percent_label(None), "—");
}
