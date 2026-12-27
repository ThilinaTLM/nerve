use super::*;
use serde_json::json;

const RESET: &str = "2026-12-01T00:00:00.000Z";

#[test]
fn token_billed_plans_report_credits_with_counts_and_overage() {
    let unlimited = json!({ "unlimited": true, "percent_remaining": 100 });
    let usage = parse_copilot(&json!({
        "copilot_plan": "individual", "token_based_billing": true,
        "quota_reset_date_utc": RESET,
        "quota_snapshots": {
            "premium_interactions": { "entitlement": "1500", "quota_remaining": 540,
                "percent_remaining": 36, "unlimited": false,
                "overage_permitted": true, "overage_count": 0 },
            "chat": unlimited.clone(), "completions": unlimited } }))
    .unwrap();
    assert_eq!(usage.plan_type.as_deref(), Some("Pro"));
    assert_eq!(
        nerve_compat::json::stringify(&usage.quotas).unwrap(),
        concat!(
            r#"[{"id":"credits","label":"AI credits","unit":"credits","usedPercent":64,"#,
            r#""resetsAt":"2026-12-01T00:00:00.000Z","resetAfterSeconds":null,"#,
            r#""windowMinutes":null,"used":960,"limit":1500,"#,
            r#""overage":{"permitted":true,"used":0}}]"#
        )
    );
}

#[test]
fn pooled_seats_report_consumption_and_the_free_shape_is_read() {
    let usage = parse_copilot(
        &json!({ "copilot_plan": "enterprise", "token_based_billing": true,
        "quota_snapshots": { "premium_interactions": { "unlimited": true,
            "credits_used": 342.5, "has_quota": false } } }),
    )
    .unwrap();
    let quota = &usage.quotas[0];
    assert_eq!(
        (quota.used_percent, quota.unlimited, quota.exhausted),
        (None, Some(true), Some(true))
    );
    assert_eq!(quota.used, Some(Some(342.5)));

    let free = parse_copilot(&json!({ "access_type_sku": "free_limited_copilot",
        "monthly_quotas": { "chat": 50 }, "limited_user_quotas": { "chat": 40 },
        "limited_user_reset_date": "2026-12-01" }))
    .unwrap();
    assert_eq!(free.plan_type.as_deref(), Some("Free"));
    assert_eq!(free.quotas[0].used, Some(Some(10.0)));
    assert_eq!(free.quotas[0].resets_at.as_deref(), Some(RESET));
    assert_eq!(parse_copilot(&json!({})), None);
    assert_eq!(
        copilot_api_host(Some("https://Corp.ghe.com/x")),
        "api.corp.ghe.com"
    );
    assert_eq!(copilot_api_host(Some("github.com")), "api.github.com");
    assert_eq!(copilot_api_host(None), "api.github.com");
}

#[test]
fn codex_windows_are_told_apart_by_length_before_position() {
    let usage = parse_codex(&json!({ "planType": "plus", "rate_limit": {
        "primary_window": { "used_percent": "10", "limit_window_seconds": 604800 },
        "secondaryWindow": { "usedPercent": 20, "windowMinutes": 300, "reset_at": 1 } } }))
    .unwrap();
    let read: Vec<_> = usage
        .quotas
        .iter()
        .map(|q| (q.id.as_str(), q.used_percent))
        .collect();
    assert_eq!(read, [("session", Some(20.0)), ("weekly", Some(10.0))]);
    assert_eq!(usage.quotas[0].reset_after_seconds, Some(0.0));
    assert_eq!(usage.plan_type.as_deref(), Some("plus"));
    assert_eq!(parse_codex(&json!({ "rate_limit": null })), None);

    let claims = r#"{"https://api.openai.com/auth.chatgpt_account_id":"flat"}"#;
    let token = format!("h.{}.s", base64::encode_url(claims.as_bytes()));
    assert_eq!(codex_account_id(&token).as_deref(), Some("flat"));
}

#[test]
fn anthropic_reads_its_two_windows() {
    let usage = parse_anthropic(
        r#"{"five_hour":{"utilization":12.5,"resets_at":"2026-12-01T00:00:00+00:00"},"seven_day":{}}"#,
    )
    .unwrap();
    assert_eq!(usage.quotas.len(), 1);
    assert_eq!(usage.quotas[0].resets_at.as_deref(), Some(RESET));
    assert_eq!(parse_anthropic("nonsense"), None);
}

/// The other cases of `copilot-client.test.ts`.
#[test]
fn request_billing_reports_premium_requests_and_the_snapshot_reset_wins() {
    let legacy = parse_copilot(&json!({ "copilot_plan": "individual_pro",
        "quota_reset_date": "2026-12-01",
        "quota_snapshots": { "premium_interactions": { "entitlement": "1500",
            "remaining": 1500, "percent_remaining": 100, "unlimited": false,
            "overage_permitted": false, "overage_count": 0 } } }))
    .unwrap();
    assert_eq!(legacy.plan_type.as_deref(), Some("Pro+"));
    assert_eq!(legacy.quotas[0].label, "Premium requests");
    assert_eq!(legacy.quotas[0].used, Some(Some(0.0)));

    let own = parse_copilot(&json!({ "quota_reset_date_utc": "2027-01-01T00:00:00.000Z",
        "quota_snapshots": { "premium_interactions": { "entitlement": "300",
            "percent_remaining": 50, "unlimited": false,
            "quota_reset_at": 1_796_083_200_i64 } } }))
    .unwrap();
    assert_eq!(own.quotas[0].resets_at.as_deref(), Some(RESET));
    assert_eq!(own.quotas[0].used, Some(Some(150.0)));
}

#[test]
fn free_allowances_are_read_in_both_shapes_and_no_quota_is_no_snapshot() {
    let credits = parse_copilot(&json!({ "access_type_sku": "free_limited_copilot",
        "token_based_billing": true,
        "quota_snapshots": {
            "premium_interactions": { "entitlement": "0", "percent_remaining": 0,
                "unlimited": false },
            "chat": { "entitlement": "50", "quota_remaining": 20, "percent_remaining": 40,
                "unlimited": false },
            "completions": { "entitlement": "2000", "quota_remaining": 760,
                "percent_remaining": 38, "unlimited": false } } }))
    .unwrap();
    assert_eq!(credits.plan_type.as_deref(), Some("Free"));
    assert_eq!(credits.quotas.len(), 1);
    let quota = &credits.quotas[0];
    assert_eq!(
        (quota.id.as_str(), quota.used, quota.limit),
        ("credits", Some(Some(30.0)), Some(Some(50.0)))
    );

    let monthly = parse_copilot(&json!({ "access_type_sku": "free_limited_copilot",
        "limited_user_reset_date": "2026-12-01",
        "monthly_quotas": { "chat": 50, "completions": 2000 },
        "limited_user_quotas": { "chat": 12, "completions": 2000 } }))
    .unwrap();
    let quota = &monthly.quotas[0];
    assert_eq!(
        (quota.id.as_str(), quota.used, quota.used_percent),
        ("chat", Some(Some(38.0)), Some(76.0))
    );
    assert_eq!(
        parse_copilot(&json!({ "copilot_plan": "individual" })),
        None
    );
    assert_eq!(copilot_api_host(Some("acme.ghe.com")), "api.acme.ghe.com");
    assert_eq!(
        copilot_api_host(Some("https://acme.ghe.com/")),
        "api.acme.ghe.com"
    );
}
